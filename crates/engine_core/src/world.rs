//! Modular Entity-Component-Property World with O(1) Secondary Indexes,
//! Cached Hierarchical World Matrices, Typed Dense ECS Storage & Copy-on-Write Undo.

use crate::ecs::{EntityHandle, GenerationalEntityAllocator, TypedComponentRegistry};
use glam::{Mat4, Quat, Vec3};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use uuid::Uuid;

pub type EntityId = Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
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

    #[inline]
    pub fn matrix(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.position)
    }

    #[inline]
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
    /// Mandato 22.01 Final §8: Circular disk area light (radius = `source_radius`).
    Disk,
    /// Mandato 22.01 Final §8: Spherical area light (radius = `source_radius`).
    Sphere,
    /// Mandato 22.01 Final §8: Cylindrical tube / line area light (`tube_length` × `source_radius`).
    Tube,
}

impl LightKind {
    pub const ALL: [LightKind; 8] = [
        LightKind::Directional,
        LightKind::Point,
        LightKind::Spot,
        LightKind::Rect,
        LightKind::Disk,
        LightKind::Sphere,
        LightKind::Tube,
        LightKind::SkyLight,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Directional => "Directional Light",
            Self::Point => "Point Light",
            Self::Spot => "Spot Light",
            Self::Rect => "Rect Area Light",
            Self::Disk => "Disk Area Light",
            Self::Sphere => "Sphere Area Light",
            Self::Tube => "Tube / Line Light",
            Self::SkyLight => "Sky Light",
        }
    }

    pub fn class_name(self) -> &'static str {
        match self {
            Self::Directional => "DirectionalLight",
            Self::Point => "PointLight",
            Self::Spot => "SpotLight",
            Self::Rect => "RectLight",
            Self::Disk => "DiskLight",
            Self::Sphere => "SphereLight",
            Self::Tube => "TubeLight",
            Self::SkyLight => "SkyLight",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Directional => "☀",
            Self::Point => "💡",
            Self::Spot => "🔦",
            Self::Rect => "▭",
            Self::Disk => "◯",
            Self::Sphere => "◉",
            Self::Tube => "▬",
            Self::SkyLight => "☁",
        }
    }

    pub fn is_area(self) -> bool {
        matches!(self, Self::Rect | Self::Disk | Self::Sphere | Self::Tube)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum LightPhotometricUnit {
    #[default]
    Unitless,
    Lux,
    Lumen,
    Candela,
    /// Luminous exitance / luminance (`cd/m²`) for physical area lights.
    Nits,
}

impl LightPhotometricUnit {
    pub fn label(self) -> &'static str {
        match self {
            Self::Unitless => "Unitless (Legacy / Scene)",
            Self::Lux => "Lux (lm/m²)",
            Self::Lumen => "Lumen (lm)",
            Self::Candela => "Candela (cd)",
            Self::Nits => "Nits (cd/m²)",
        }
    }

    pub fn for_kind(kind: LightKind) -> &'static [LightPhotometricUnit] {
        match kind {
            LightKind::Directional | LightKind::SkyLight => &[Self::Unitless, Self::Lux],
            LightKind::Point | LightKind::Spot => &[Self::Unitless, Self::Candela, Self::Lumen],
            LightKind::Rect | LightKind::Disk | LightKind::Sphere | LightKind::Tube => {
                &[Self::Unitless, Self::Lumen, Self::Candela, Self::Nits]
            }
        }
    }
}

fn default_color_temperature_k() -> f32 {
    6500.0
}

fn default_light_source_radius() -> f32 {
    0.05
}

fn default_true_bool() -> bool {
    true
}

fn default_one_f32() -> f32 {
    1.0
}

fn default_tube_length() -> f32 {
    1.5
}

fn default_all_layers() -> u32 {
    0xFFFF_FFFF
}

/// Real UE5 Light Component attached to Light Actors in the World Outliner.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    /// Mandato 22.01B: `false` = Legacy attenuation (preserves existing scenes),
    /// `true` = Physical inverse-square (`1/d²`) + photometric units.
    #[serde(default)]
    pub physical_mode: bool,
    /// Photometric unit used when `physical_mode == true` (Lux for Directional, Candela/Lumen/Nits for local/area).
    #[serde(default)]
    pub photometric_unit: LightPhotometricUnit,
    /// Correlated color temperature in Kelvin `[1500..15000]` (D65 = 6500K).
    #[serde(default = "default_color_temperature_k")]
    pub color_temperature_k: f32,
    /// When `true`, multiplies the light's linear RGB color by the Kelvin Planckian locus tint.
    #[serde(default)]
    pub use_temperature: bool,
    /// Physical emitter radius in meters (clamps near-field `1/d²` singularity, default `0.05` m; also Disk/Sphere/Tube radius).
    #[serde(default = "default_light_source_radius")]
    pub source_radius: f32,
    /// Green-magenta chromaticity tint `[-1.0 .. +1.0]` applied with temperature (Mandato 22.01 Final §5).
    #[serde(default)]
    pub color_tint: f32,
    /// When `true` (default), normalizes Kelvin RGB to unit Rec.709 luminance so changing K preserves luminous flux.
    #[serde(default = "default_true_bool")]
    pub normalize_temperature_luminance: bool,
    /// Emits from both front and back faces for Rect/Disk area lights (halves per-side candela for fixed Lumens).
    #[serde(default)]
    pub two_sided: bool,
    /// Length in meters for `LightKind::Tube` (line/cylinder area light).
    #[serde(default = "default_tube_length")]
    pub tube_length: f32,
    /// Artistic/lighting contribution multipliers (default 1.0).
    #[serde(default = "default_one_f32")]
    pub direct_intensity_scale: f32,
    #[serde(default = "default_one_f32")]
    pub indirect_intensity_scale: f32,
    #[serde(default = "default_one_f32")]
    pub specular_intensity_scale: f32,
    #[serde(default = "default_one_f32")]
    pub volumetric_intensity_scale: f32,
    /// Bitmask of lighting layers (`0xFFFF_FFFF` = all layers; allows character-only key/rim lights!).
    #[serde(default = "default_all_layers")]
    pub light_layer_mask: u32,
    /// Static vs dynamic classification for probe/shadow caching.
    #[serde(default)]
    pub is_static: bool,
}

impl Default for LightComponent {
    fn default() -> Self {
        Self::point([1.0, 1.0, 1.0], 1.0, 10.0)
    }
}

impl LightComponent {
    fn base_extended(kind: LightKind) -> Self {
        Self {
            kind,
            color: [1.0, 1.0, 1.0],
            intensity: 1.0,
            radius: 10.0,
            inner_cone_deg: 25.0,
            outer_cone_deg: 40.0,
            rect_width: 2.0,
            rect_height: 1.0,
            cast_shadows: true,
            physical_mode: false,
            photometric_unit: LightPhotometricUnit::Unitless,
            color_temperature_k: 6500.0,
            use_temperature: false,
            source_radius: 0.05,
            color_tint: 0.0,
            normalize_temperature_luminance: true,
            two_sided: false,
            tube_length: 1.5,
            direct_intensity_scale: 1.0,
            indirect_intensity_scale: 1.0,
            specular_intensity_scale: 1.0,
            volumetric_intensity_scale: 1.0,
            light_layer_mask: 0xFFFF_FFFF,
            is_static: false,
        }
    }

    pub fn directional() -> Self {
        Self {
            color: [1.0, 0.97, 0.92],
            intensity: 2.8,
            radius: 100.0,
            ..Self::base_extended(LightKind::Directional)
        }
    }

    pub fn point(color: [f32; 3], intensity: f32, radius: f32) -> Self {
        Self {
            color,
            intensity,
            radius,
            ..Self::base_extended(LightKind::Point)
        }
    }

    pub fn spot(
        color: [f32; 3],
        intensity: f32,
        radius: f32,
        inner_deg: f32,
        outer_deg: f32,
    ) -> Self {
        Self {
            color,
            intensity,
            radius,
            inner_cone_deg: inner_deg,
            outer_cone_deg: outer_deg,
            ..Self::base_extended(LightKind::Spot)
        }
    }

    pub fn rect(color: [f32; 3], intensity: f32, radius: f32, width: f32, height: f32) -> Self {
        Self {
            color,
            intensity,
            radius,
            rect_width: width,
            rect_height: height,
            ..Self::base_extended(LightKind::Rect)
        }
    }

    pub fn disk(color: [f32; 3], intensity: f32, radius: f32, disk_radius: f32) -> Self {
        Self {
            color,
            intensity,
            radius,
            source_radius: disk_radius.max(0.05),
            ..Self::base_extended(LightKind::Disk)
        }
    }

    pub fn sphere(color: [f32; 3], intensity: f32, radius: f32, sphere_radius: f32) -> Self {
        Self {
            color,
            intensity,
            radius,
            source_radius: sphere_radius.max(0.05),
            ..Self::base_extended(LightKind::Sphere)
        }
    }

    pub fn tube(
        color: [f32; 3],
        intensity: f32,
        radius: f32,
        length: f32,
        tube_radius: f32,
    ) -> Self {
        Self {
            color,
            intensity,
            radius,
            tube_length: length.max(0.1),
            source_radius: tube_radius.max(0.03),
            ..Self::base_extended(LightKind::Tube)
        }
    }

    pub fn sky_light(color: [f32; 3], intensity: f32) -> Self {
        Self {
            color,
            intensity,
            radius: 500.0,
            cast_shadows: false,
            ..Self::base_extended(LightKind::SkyLight)
        }
    }

    /// Enables Physical lighting mode (`1/d²` inverse-square attenuation + photometric unit).
    pub fn with_physical(mut self, unit: LightPhotometricUnit, intensity: f32) -> Self {
        self.physical_mode = true;
        self.photometric_unit = unit;
        self.intensity = intensity;
        self
    }

    /// Enables Kelvin color temperature tinting (`[1500..15000] K`).
    pub fn with_temperature(mut self, kelvin: f32) -> Self {
        self.use_temperature = true;
        self.color_temperature_k = kelvin.clamp(1500.0, 15000.0);
        self
    }

    /// Sets the emitter source radius in meters (clamps near-field `1/d²`).
    pub fn with_source_radius(mut self, radius_m: f32) -> Self {
        self.source_radius = radius_m.clamp(0.03, 5.0);
        self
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
    /// Enables a 2D pre-rendered background plate for this camera.
    #[serde(default)]
    pub use_prerendered: bool,
    /// Path (relative to project/workspace or absolute) to the 2D background plate image (`.png` / `.jpg`).
    #[serde(default)]
    pub prerendered_plate_path: String,
    /// Optional path to a grayscale depth / foreground occlusion mask (`.png`).
    #[serde(default)]
    pub depth_map_path: String,
}

fn default_cam_fov() -> f32 {
    48.0
}
fn default_cam_track_speed() -> f32 {
    4.5
}
fn default_cam_target_y() -> f32 {
    1.25
}
fn default_cam_max_yaw() -> f32 {
    65.0
}
fn default_cam_max_pitch() -> f32 {
    35.0
}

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

fn default_trigger_hyst() -> f32 {
    0.18
}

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

/// UE5 Level Sequence / Cutscene Actor Component (`CutsceneActor`).
/// Place this Actor in a level to enable a cutscene; toggle `auto_play` to start it automatically
/// on level load / New Game, or trigger it explicitly from a Level Blueprint via `PlayCutscene`!
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CutsceneComponent {
    #[serde(default = "default_cutscene_id")]
    pub cutscene_id: String,
    #[serde(default = "default_true_flag")]
    pub auto_play: bool,
    #[serde(default = "default_true_flag")]
    pub play_once: bool,
    #[serde(default = "default_cutscene_dur")]
    pub duration: f32,
    #[serde(default = "default_cutscene_speaker")]
    pub speaker: String,
    #[serde(default = "default_cutscene_line")]
    pub dialogue_line: String,
    #[serde(default = "default_cutscene_dstart")]
    pub dialogue_start: f32,
    #[serde(default = "default_cutscene_dend")]
    pub dialogue_end: f32,
}

fn default_cutscene_id() -> String {
    "HotelRoom_WakeUp".into()
}
fn default_true_flag() -> bool {
    true
}
fn default_cutscene_dur() -> f32 {
    8.2
}
fn default_cutscene_speaker() -> String {
    "PROTAGONISTA".into()
}
fn default_cutscene_line() -> String {
    "Dove mi trovo?".into()
}
fn default_cutscene_dstart() -> f32 {
    4.1
}
fn default_cutscene_dend() -> f32 {
    6.5
}

impl Default for CutsceneComponent {
    fn default() -> Self {
        Self {
            cutscene_id: default_cutscene_id(),
            auto_play: true,
            play_once: true,
            duration: default_cutscene_dur(),
            speaker: default_cutscene_speaker(),
            dialogue_line: default_cutscene_line(),
            dialogue_start: default_cutscene_dstart(),
            dialogue_end: default_cutscene_dend(),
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
    /// Stable cross-stream / cross-save Persistent Identifier (`Mandato 09 §4`).
    #[serde(default)]
    pub persistent_id: Option<crate::persistence_id::PersistentId>,
    /// Persistence policy controlling how this entity is serialized & streamed (`Mandato 09 §10`).
    #[serde(default)]
    pub persistence_policy: crate::persistence_id::PersistencePolicy,
    /// Optional UE5 Level Sequence / Cutscene Component (AutoPlay, Dialogue, Duration).
    #[serde(default)]
    pub cutscene: Option<CutsceneComponent>,
    /// Compact O(1) functional capability bitmask (`Damageable`, `Interactable`, `Drivable`, etc., Mandato 12 §11).
    #[serde(default)]
    pub capabilities: crate::capabilities::CapabilitySet,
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
            persistent_id: None,
            persistence_policy: crate::persistence_id::PersistencePolicy::Persistent,
            cutscene: None,
            capabilities: crate::capabilities::CapabilitySet::default(),
            components: BTreeMap::new(),
        }
    }

    #[inline]
    pub fn with_capability(mut self, flag: u32) -> Self {
        self.capabilities.insert(flag);
        self
    }

    #[inline]
    pub fn has_capability(&self, flag: u32) -> bool {
        self.capabilities.contains(flag)
    }

    pub fn with_persistent_id(mut self, pid: crate::persistence_id::PersistentId) -> Self {
        self.persistent_id = Some(pid);
        self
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

    pub fn with_cutscene(mut self, cutscene: CutsceneComponent) -> Self {
        self.cutscene = Some(cutscene);
        self
    }
}

#[inline]
fn fnv1a_hash_str(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in s.as_bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// Inline single-entry bucket avoiding per-entity heap `Vec` allocation for unique entity names (Mandato 11B §6).
enum IdBucket {
    Single(EntityId),
    Multi(Vec<EntityId>),
}

impl IdBucket {
    #[inline]
    fn push(&mut self, id: EntityId) {
        match self {
            Self::Single(existing) => {
                let first = *existing;
                *self = Self::Multi(vec![first, id]);
            }
            Self::Multi(v) => v.push(id),
        }
    }

    #[inline]
    fn remove(&mut self, id: EntityId) -> bool {
        match self {
            Self::Single(existing) => *existing == id,
            Self::Multi(v) => {
                v.retain(|&x| x != id);
                v.is_empty()
            }
        }
    }

    #[inline]
    fn find_matching<'a>(
        &self,
        entities: &'a BTreeMap<EntityId, Entity>,
        name: &str,
    ) -> Option<EntityId> {
        match self {
            Self::Single(id) => entities.get(id).filter(|e| e.name == name).map(|_| *id),
            Self::Multi(v) => v
                .iter()
                .copied()
                .find(|id| entities.get(id).map(|e| e.name == name).unwrap_or(false)),
        }
    }
}

/// Internal O(1) secondary lookup & hierarchical transform cache (`#[serde(skip)]`).
#[derive(Default)]
struct WorldAccel {
    built: bool,
    indexed_len: usize,
    by_name_hash: HashMap<u64, IdBucket>,
    by_tag: HashMap<String, Vec<EntityId>>,
    indexed_name_hash_of: HashMap<EntityId, u64>,
    indexed_tags_of: HashMap<EntityId, Vec<String>>,
    indexed_parent_of: HashMap<EntityId, EntityId>,
    children_of: HashMap<EntityId, Vec<EntityId>>,
    world_matrices: HashMap<EntityId, Mat4>,
    subtree_stack: Vec<EntityId>,
    dirty_entities: Vec<EntityId>,
    dirty_set: HashSet<EntityId>,
}

impl WorldAccel {
    fn clear(&mut self) {
        self.built = false;
        self.indexed_len = 0;
        self.by_name_hash.clear();
        self.by_tag.clear();
        self.indexed_name_hash_of.clear();
        self.indexed_tags_of.clear();
        self.indexed_parent_of.clear();
        self.children_of.clear();
        self.world_matrices.clear();
        self.subtree_stack.clear();
        self.dirty_entities.clear();
        self.dirty_set.clear();
    }

    #[inline]
    fn insert_name_hash(&mut self, id: EntityId, name: &str) {
        let h = fnv1a_hash_str(name);
        self.indexed_name_hash_of.insert(id, h);
        match self.by_name_hash.get_mut(&h) {
            Some(bucket) => bucket.push(id),
            None => {
                self.by_name_hash.insert(h, IdBucket::Single(id));
            }
        }
    }

    #[inline]
    fn remove_name_hash(&mut self, id: EntityId, old_hash: u64) {
        if let Some(bucket) = self.by_name_hash.get_mut(&old_hash) {
            if bucket.remove(id) {
                self.by_name_hash.remove(&old_hash);
            }
        }
    }

    #[inline]
    fn push_tag_id(&mut self, tag: &str, id: EntityId) {
        if let Some(v) = self.by_tag.get_mut(tag) {
            v.push(id);
        } else {
            self.by_tag.insert(tag.to_string(), vec![id]);
        }
    }

    fn rebuild_full(&mut self, entities: &BTreeMap<EntityId, Entity>) {
        self.clear();
        let cap = entities.len();
        self.by_name_hash.reserve(cap);
        self.indexed_name_hash_of.reserve(cap);
        self.world_matrices.reserve(cap);

        for (&id, ent) in entities {
            self.insert_name_hash(id, &ent.name);
            if !ent.tags.is_empty() {
                let mut tvec = Vec::with_capacity(ent.tags.len());
                for tag in &ent.tags {
                    self.push_tag_id(tag, id);
                    tvec.push(tag.clone());
                }
                self.indexed_tags_of.insert(id, tvec);
            }
            if let Some(pid) = ent.parent {
                self.indexed_parent_of.insert(id, pid);
                self.children_of.entry(pid).or_default().push(id);
            }
        }
        self.indexed_len = cap;
        self.built = true;
    }

    fn insert_entity(&mut self, ent: &Entity) {
        if !self.built {
            return;
        }
        let id = ent.id;
        self.insert_name_hash(id, &ent.name);
        if !ent.tags.is_empty() {
            let mut tvec = Vec::with_capacity(ent.tags.len());
            for tag in &ent.tags {
                self.push_tag_id(tag, id);
                tvec.push(tag.clone());
            }
            self.indexed_tags_of.insert(id, tvec);
        }
        if let Some(pid) = ent.parent {
            self.indexed_parent_of.insert(id, pid);
            self.children_of.entry(pid).or_default().push(id);
        }
        self.world_matrices.remove(&id);
        self.indexed_len += 1;
    }

    fn remove_entity(&mut self, id: EntityId, journal: &mut RenderChangeJournal) {
        if !self.built {
            return;
        }
        if let Some(old_hash) = self.indexed_name_hash_of.remove(&id) {
            self.remove_name_hash(id, old_hash);
        }
        if let Some(old_tags) = self.indexed_tags_of.remove(&id) {
            for t in old_tags {
                if let Some(v) = self.by_tag.get_mut(&t) {
                    v.retain(|&x| x != id);
                    if v.is_empty() {
                        self.by_tag.remove(&t);
                    }
                }
            }
        }
        if let Some(old_parent) = self.indexed_parent_of.remove(&id) {
            if let Some(ch) = self.children_of.get_mut(&old_parent) {
                ch.retain(|&x| x != id);
            }
        }
        // A child retains its authored parent ID even if the parent is temporarily absent.
        // Keep the reverse edges so a replacement or restore of that ID can invalidate it again.
        self.update_transform_subtree(id, true, Some(journal));
        self.dirty_set.remove(&id);
        self.indexed_len = self.indexed_len.saturating_sub(1);
    }

    fn mark_entity_dirty(&mut self, id: EntityId) {
        if self.built && self.dirty_set.insert(id) {
            self.dirty_entities.push(id);
        }
    }

    fn update_transform_subtree(
        &mut self,
        root: EntityId,
        invalidate_matrices: bool,
        mut journal: Option<&mut RenderChangeJournal>,
    ) {
        if invalidate_matrices {
            self.world_matrices.remove(&root);
        }
        let Some(children) = self.children_of.get(&root) else {
            return;
        };
        let stack = &mut self.subtree_stack;
        stack.extend(children.iter().copied());
        while let Some(child) = stack.pop() {
            // Each entity has one parent, so a reachable cycle must return to the root.
            if child == root {
                continue;
            }
            if invalidate_matrices {
                self.world_matrices.remove(&child);
            }
            if let Some(journal) = journal.as_deref_mut() {
                journal.mark_dirty(child);
            }
            if let Some(children) = self.children_of.get(&child) {
                stack.extend(children.iter().copied());
            }
        }
    }

    fn flush_dirty(&mut self, entities: &BTreeMap<EntityId, Entity>) {
        if !self.built || self.indexed_len != entities.len() {
            self.rebuild_full(entities);
            return;
        }
        if self.dirty_entities.is_empty() {
            return;
        }
        let dirty = std::mem::take(&mut self.dirty_entities);
        self.dirty_set.clear();

        for id in dirty {
            let Some(ent) = entities.get(&id) else {
                continue;
            };
            // 1. Check if name changed
            let new_hash = fnv1a_hash_str(&ent.name);
            let old_hash = self.indexed_name_hash_of.get(&id).copied();
            if old_hash != Some(new_hash) {
                if let Some(oh) = old_hash {
                    self.remove_name_hash(id, oh);
                }
                self.insert_name_hash(id, &ent.name);
            }

            // 2. Check if tags changed
            let tags_changed = match self.indexed_tags_of.get(&id) {
                Some(old_t) => {
                    old_t.len() != ent.tags.len() || old_t.iter().any(|t| !ent.tags.contains(t))
                }
                None => !ent.tags.is_empty(),
            };
            if tags_changed {
                if let Some(old_tags) = self.indexed_tags_of.remove(&id) {
                    for t in old_tags {
                        if let Some(v) = self.by_tag.get_mut(&t) {
                            v.retain(|&x| x != id);
                        }
                    }
                }
                if !ent.tags.is_empty() {
                    let mut tvec = Vec::with_capacity(ent.tags.len());
                    for tag in &ent.tags {
                        self.push_tag_id(tag, id);
                        tvec.push(tag.clone());
                    }
                    self.indexed_tags_of.insert(id, tvec);
                }
            }

            // 3. Check if parent changed
            let old_parent = self.indexed_parent_of.get(&id).copied();
            if old_parent != ent.parent {
                if let Some(op) = old_parent {
                    if let Some(ch) = self.children_of.get_mut(&op) {
                        ch.retain(|&x| x != id);
                    }
                }
                if let Some(np) = ent.parent {
                    self.children_of.entry(np).or_default().push(id);
                    self.indexed_parent_of.insert(id, np);
                } else {
                    self.indexed_parent_of.remove(&id);
                }
            }

            // 4. Always invalidate world matrix for this entity and its descendants
            self.update_transform_subtree(id, true, None);
        }
    }
}

/// Compact ECS-to-Renderer incremental change journal (Mandato 11E §4).
/// Avoids per-entity heap events and automatically collapses bulk mutations (>16k) into a single full rebuild.
#[derive(Default)]
pub struct RenderChangeJournal {
    pub dirty_entities: Vec<EntityId>,
    dirty_set: HashSet<EntityId>,
    pub removed_entities: Vec<EntityId>,
    pub full_rebuild_needed: bool,
    pub revision_bump: u64,
}

impl RenderChangeJournal {
    #[inline]
    pub fn mark_dirty(&mut self, id: EntityId) {
        if self.full_rebuild_needed {
            return;
        }
        if self.dirty_set.insert(id) {
            if self.dirty_entities.len() >= 16_384 {
                self.full_rebuild_needed = true;
                self.dirty_entities.clear();
                self.dirty_set.clear();
            } else {
                self.dirty_entities.push(id);
            }
        }
    }

    #[inline]
    pub fn mark_removed(&mut self, id: EntityId) {
        if self.full_rebuild_needed {
            return;
        }
        self.removed_entities.push(id);
        if self.removed_entities.len() >= 16_384 {
            self.full_rebuild_needed = true;
            self.dirty_entities.clear();
            self.dirty_set.clear();
            self.removed_entities.clear();
        }
    }

    #[inline]
    pub fn mark_full_rebuild(&mut self) {
        self.full_rebuild_needed = true;
        self.dirty_entities.clear();
        self.dirty_set.clear();
        self.removed_entities.clear();
        self.revision_bump = self.revision_bump.wrapping_add(1);
    }

    pub fn drain(&mut self) -> (Vec<EntityId>, Vec<EntityId>, bool) {
        let full = self.full_rebuild_needed;
        self.full_rebuild_needed = false;
        self.dirty_set.clear();
        (
            std::mem::take(&mut self.dirty_entities),
            std::mem::take(&mut self.removed_entities),
            full,
        )
    }
}

#[derive(Serialize, Deserialize)]
pub struct World {
    pub level_name: String,
    pub entities: BTreeMap<EntityId, Entity>,
    #[serde(skip)]
    pub handles: GenerationalEntityAllocator,
    #[serde(skip)]
    pub typed_components: TypedComponentRegistry,
    #[serde(skip)]
    accel: RwLock<WorldAccel>,
    #[serde(skip, default = "next_world_instance_id")]
    instance_id: u64,
    #[serde(skip)]
    revision_counter: u64,
    #[serde(skip)]
    entity_revisions: HashMap<EntityId, u64>,
    #[serde(skip)]
    render_journal: RwLock<RenderChangeJournal>,
}

fn next_world_instance_id() -> u64 {
    static NEXT_ID: AtomicU64 = AtomicU64::new(1);
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

impl std::fmt::Debug for World {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("World")
            .field("level_name", &self.level_name)
            .field("entity_count", &self.entities.len())
            .finish()
    }
}

impl Clone for World {
    fn clone(&self) -> Self {
        Self {
            level_name: self.level_name.clone(),
            entities: self.entities.clone(),
            handles: self.handles.clone(),
            typed_components: TypedComponentRegistry::default(),
            accel: RwLock::new(WorldAccel::default()),
            instance_id: next_world_instance_id(),
            revision_counter: self.revision_counter,
            entity_revisions: self.entity_revisions.clone(),
            render_journal: RwLock::new(RenderChangeJournal {
                full_rebuild_needed: true,
                ..Default::default()
            }),
        }
    }
}

impl Default for World {
    fn default() -> Self {
        // Keep `accel.built = false` so bulk `spawn()` loops incur zero secondary-index
        // HashMap/String overhead; `ensure_built()` lazily builds with pre-reserved capacity
        // on the first `find_by_name` / `find_by_tag` / `children_of` query (Mandato 11 P9).
        let accel = WorldAccel::default();
        Self {
            level_name: "MainLevel".into(),
            entities: BTreeMap::new(),
            handles: GenerationalEntityAllocator::default(),
            typed_components: TypedComponentRegistry::default(),
            accel: RwLock::new(accel),
            instance_id: next_world_instance_id(),
            revision_counter: 1,
            entity_revisions: HashMap::new(),
            render_journal: RwLock::new(RenderChangeJournal {
                full_rebuild_needed: true,
                ..Default::default()
            }),
        }
    }
}

impl World {
    /// Process-local identity used alongside revisions when consumers switch between worlds.
    pub fn instance_id(&self) -> u64 {
        self.instance_id
    }

    pub fn new(level_name: impl Into<String>) -> Self {
        Self {
            level_name: level_name.into(),
            ..Self::default()
        }
    }

    #[inline]
    fn bump_entity_revision(&mut self, id: EntityId) -> u64 {
        self.revision_counter = self.revision_counter.wrapping_add(1).max(1);
        self.entity_revisions.insert(id, self.revision_counter);
        self.render_journal.get_mut().mark_dirty(id);
        self.revision_counter
    }

    #[inline]
    pub fn entity_revision(&self, id: EntityId) -> u64 {
        self.entity_revisions.get(&id).copied().unwrap_or(0)
    }

    /// Monotonic world scene revision combining entity mutations and explicit cache invalidations (Mandato 11E §4).
    #[inline]
    pub fn effective_scene_revision(&self) -> u64 {
        self.revision_counter
            .wrapping_add(self.render_journal.read().revision_bump)
    }

    /// Drains incremental render changes `(dirty_entities, removed_entities, full_rebuild_needed)` without requiring `&mut World`.
    pub fn drain_render_journal(&self) -> (Vec<EntityId>, Vec<EntityId>, bool) {
        self.render_journal.write().drain()
    }

    /// Looks up a live entity by its stable `PersistentId`.
    pub fn find_by_persistent_id(
        &self,
        pid: crate::persistence_id::PersistentId,
    ) -> Option<&Entity> {
        self.entities
            .values()
            .find(|e| e.persistent_id == Some(pid))
    }

    /// Explicitly marks acceleration indexes and render caches stale after direct `world.entities` map manipulation.
    pub fn invalidate_caches(&self) {
        self.accel.write().clear();
        self.render_journal.write().mark_full_rebuild();
    }

    /// Flushes any registered serializable typed ECS columns back into `Entity.components` JSON bags.
    pub fn sync_typed_components_to_json(&mut self) {
        self.typed_components
            .sync_all_to_json_bags(&mut self.entities);
    }

    pub fn spawn(&mut self, entity: Entity) -> EntityId {
        self.spawn_with_handle(entity).0
    }

    /// Bulk-spawns entities with pre-reserved revision storage and lazy index rebuild (Mandato 11 P9).
    pub fn spawn_batch(&mut self, entities: impl IntoIterator<Item = Entity>) -> Vec<EntityId> {
        let iter = entities.into_iter();
        let (lower, _) = iter.size_hint();
        self.entity_revisions.reserve(lower);
        let mut ids = Vec::with_capacity(lower);
        for entity in iter {
            ids.push(self.spawn(entity));
        }
        ids
    }

    pub fn spawn_with_handle(&mut self, entity: Entity) -> (EntityId, EntityHandle) {
        let id = entity.id;
        let accel = self.accel.get_mut();
        if accel.built {
            let journal = self.render_journal.get_mut();
            if self.entities.contains_key(&id) {
                accel.remove_entity(id, journal);
            } else if accel.children_of.contains_key(&id) {
                accel.update_transform_subtree(id, true, Some(journal));
            }
            accel.insert_entity(&entity);
        }
        let handle = self.handles.allocate_for(id);
        self.bump_entity_revision(id);
        self.entities.insert(id, entity);
        (id, handle)
    }

    pub fn despawn(&mut self, id: EntityId) -> Option<Entity> {
        let removed = self.entities.remove(&id);
        if removed.is_some() {
            self.revision_counter = self.revision_counter.wrapping_add(1).max(1);
            self.handles.free_uuid(id);
            self.typed_components.remove_all_for_entity(id);
            self.entity_revisions.remove(&id);
            let journal = self.render_journal.get_mut();
            self.accel.get_mut().remove_entity(id, journal);
            journal.mark_removed(id);
        }
        removed
    }

    pub(crate) fn clear_entities(&mut self) {
        self.entities.clear();
        self.handles.clear();
        self.typed_components = TypedComponentRegistry::default();
        self.entity_revisions.clear();
        self.invalidate_caches();
    }

    #[inline]
    pub fn get(&self, id: EntityId) -> Option<&Entity> {
        self.entities.get(&id)
    }

    #[inline]
    pub fn get_by_handle(&self, handle: EntityHandle) -> Option<&Entity> {
        let id = self.handles.resolve(handle)?;
        self.entities.get(&id)
    }

    /// Splits borrow between `entities` and `typed_components` so native dense ECS components
    /// can be hydrated/mutated alongside entity transforms in a single pass with zero serde copies!
    #[inline]
    pub fn split_entities_and_typed(
        &mut self,
    ) -> (&mut BTreeMap<EntityId, Entity>, &mut TypedComponentRegistry) {
        // Any entity transform might be updated by caller; mark matrix cache & render journal dirty while preserving typed columns
        self.accel.get_mut().world_matrices.clear();
        self.render_journal.get_mut().mark_full_rebuild();
        (&mut self.entities, &mut self.typed_components)
    }

    #[inline]
    pub fn get_mut(&mut self, id: EntityId) -> Option<&mut Entity> {
        if self.entities.contains_key(&id) {
            self.bump_entity_revision(id);
            let accel = self.accel.get_mut();
            accel.mark_entity_dirty(id);
            if accel.built {
                accel.update_transform_subtree(id, false, Some(self.render_journal.get_mut()));
            }
            self.entities.get_mut(&id)
        } else {
            None
        }
    }

    /// Fast transform setter that invalidates ONLY this entity's transform subtree without re-checking name/tag indexes.
    pub fn set_transform(&mut self, id: EntityId, transform: Transform) -> bool {
        let Some(ent) = self.entities.get_mut(&id) else {
            return false;
        };
        if ent.transform != transform {
            ent.transform = transform;
            self.bump_entity_revision(id);
            let accel = self.accel.get_mut();
            if accel.built && accel.indexed_len == self.entities.len() {
                accel.update_transform_subtree(id, true, Some(self.render_journal.get_mut()));
            }
        }
        true
    }

    pub fn add_tag(&mut self, id: EntityId, tag: impl Into<String>) -> bool {
        let tag = tag.into();
        let Some(ent) = self.entities.get_mut(&id) else {
            return false;
        };
        let inserted = ent.tags.insert(tag.clone());
        if inserted {
            self.bump_entity_revision(id);
            let accel = self.accel.get_mut();
            if accel.built && accel.indexed_len == self.entities.len() {
                accel.push_tag_id(&tag, id);
                accel.indexed_tags_of.entry(id).or_default().push(tag);
            }
        }
        inserted
    }

    pub fn remove_tag(&mut self, id: EntityId, tag: &str) -> bool {
        let Some(ent) = self.entities.get_mut(&id) else {
            return false;
        };
        let removed = ent.tags.remove(tag);
        if removed {
            self.bump_entity_revision(id);
            let accel = self.accel.get_mut();
            if accel.built && accel.indexed_len == self.entities.len() {
                if let Some(v) = accel.by_tag.get_mut(tag) {
                    v.retain(|&x| x != id);
                }
                if let Some(tvec) = accel.indexed_tags_of.get_mut(&id) {
                    tvec.retain(|t| t != tag);
                }
            }
        }
        removed
    }

    fn ensure_accel_synced(&self) {
        {
            let accel = self.accel.read();
            if accel.built
                && accel.indexed_len == self.entities.len()
                && accel.dirty_entities.is_empty()
            {
                return;
            }
        }
        self.accel.write().flush_dirty(&self.entities);
    }

    /// Pre-warms secondary lookup indexes off the frame critical path (e.g. after level load or streaming).
    pub fn prepare_indexes(&self) {
        self.ensure_accel_synced();
    }

    /// O(1) indexed lookup by actor name (zero String allocation; collision-checked against entity name).
    pub fn find_by_name(&self, name: &str) -> Option<&Entity> {
        self.ensure_accel_synced();
        let name_hash = fnv1a_hash_str(name);
        let id = {
            let accel = self.accel.read();
            accel
                .by_name_hash
                .get(&name_hash)
                .and_then(|bucket| bucket.find_matching(&self.entities, name))
        };
        if let Some(valid_id) = id {
            return self.entities.get(&valid_id);
        }
        // Fallback if caller mutated `entity.name` directly through `world.entities`
        let found = self.entities.values().find(|e| e.name == name);
        if found.is_some() {
            self.invalidate_caches();
        }
        found
    }

    /// O(K) indexed lookup returning all entities carrying `tag` (where K = matching count, not total world size N!).
    pub fn find_by_tag(&self, tag: &str) -> Vec<&Entity> {
        self.ensure_accel_synced();
        let accel = self.accel.read();
        let Some(ids) = accel.by_tag.get(tag) else {
            return Vec::new();
        };
        let mut out = Vec::with_capacity(ids.len());
        for &id in ids {
            if let Some(ent) = self.entities.get(&id) {
                out.push(ent);
            }
        }
        out
    }

    /// Direct children in the hierarchy, including inactive entities.
    pub fn child_ids(&self, parent: EntityId) -> Vec<EntityId> {
        self.ensure_accel_synced();
        self.accel
            .read()
            .children_of
            .get(&parent)
            .cloned()
            .unwrap_or_default()
    }

    /// Evaluates hierarchical world matrix with subtree-dirty memoization:
    /// unchanged static/hierarchical entities return their cached `Mat4` in O(1)!
    pub fn world_matrix(&self, id: EntityId) -> Mat4 {
        self.ensure_accel_synced();
        if let Some(&cached) = self.accel.read().world_matrices.get(&id) {
            return cached;
        }

        // Keep shallow hierarchies on the stack and grow only for deeper ones.
        let mut chain = [EntityId::nil(); 32];
        let mut chain_len = 0usize;
        let mut deep_chain = Vec::new();
        let mut deep_seen = HashSet::new();
        let mut base_mat = Mat4::IDENTITY;
        let mut cursor = Some(id);

        {
            let accel = self.accel.read();
            while let Some(curr) = cursor {
                if let Some(&cached_anc) = accel.world_matrices.get(&curr) {
                    base_mat = cached_anc;
                    break;
                }
                let Some(e) = self.entities.get(&curr) else {
                    break;
                };
                let cycle = if chain_len < chain.len() {
                    if chain[..chain_len].contains(&curr) {
                        true
                    } else {
                        chain[chain_len] = curr;
                        chain_len += 1;
                        false
                    }
                } else {
                    if deep_seen.is_empty() {
                        deep_seen.extend(chain);
                    }
                    let new = deep_seen.insert(curr);
                    if new {
                        deep_chain.push(curr);
                    }
                    !new
                };
                if cycle {
                    // A cyclic hierarchy has no world-space origin. Return local space
                    // deterministically without caching a partial world matrix.
                    return self.entities[&id].transform.matrix();
                }
                cursor = e.parent;
            }
        }

        if chain_len == 0 {
            return base_mat;
        }

        let mut accel = self.accel.write();
        let mut mat = base_mat;
        for &cid in deep_chain
            .iter()
            .rev()
            .chain(chain[..chain_len].iter().rev())
        {
            if let Some(e) = self.entities.get(&cid) {
                mat = mat * e.transform.matrix();
                if accel.built {
                    accel.world_matrices.insert(cid, mat);
                }
            }
        }
        mat
    }

    pub fn save_to_file(&self, path: &std::path::Path) -> anyhow::Result<()> {
        if let Some(p) = path.parent() {
            if !p.as_os_str().is_empty() {
                std::fs::create_dir_all(p)?;
            }
        }
        let mut saved_world = self.clone();
        self.typed_components
            .sync_all_to_json_bags(&mut saved_world.entities);
        saved_world
            .entities
            .retain(|_, entity| entity.persistent && !entity.tags.contains("NoSave"));
        let json = serde_json::to_string_pretty(&saved_world)?;
        std::fs::write(path, json)?;
        Ok(())
    }

    pub fn load_from_file(path: &std::path::Path) -> anyhow::Result<Self> {
        let json = std::fs::read_to_string(path)?;
        let mut w: Self = serde_json::from_str(&json)?;
        for &id in w.entities.keys() {
            w.handles.allocate_for(id);
            w.revision_counter = w.revision_counter.wrapping_add(1).max(1);
            w.entity_revisions.insert(id, w.revision_counter);
        }
        Ok(w)
    }
}

#[cfg(test)]
mod serialization_tests {
    use super::*;

    #[test]
    fn distinct_loaded_worlds_have_distinct_cache_identities() {
        let json = serde_json::to_value(World::default()).unwrap();
        assert!(json.get("instance_id").is_none());
        let first: World = serde_json::from_value(json.clone()).unwrap();
        let second: World = serde_json::from_value(json).unwrap();
        assert_eq!(
            first.effective_scene_revision(),
            second.effective_scene_revision()
        );
        assert_ne!(first.instance_id(), second.instance_id());
        assert_ne!(first.instance_id(), first.clone().instance_id());
    }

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

    #[test]
    fn secondary_indexes_and_subtree_matrix_cache_stay_exact() {
        let mut world = World::new("IndexTest");
        let parent_id = world.spawn(
            Entity::new("Parent")
                .with_transform(Transform::from_xyz(10.0, 0.0, 0.0))
                .with_tag("GroupA"),
        );
        let mut child = Entity::new("Child")
            .with_transform(Transform::from_xyz(0.0, 5.0, 0.0))
            .with_tag("GroupA")
            .with_tag("Leaf");
        child.parent = Some(parent_id);
        let child_id = world.spawn(child);

        assert_eq!(world.find_by_name("Child").unwrap().id, child_id);
        assert_eq!(world.child_ids(parent_id), vec![child_id]);
        assert_eq!(world.find_by_tag("GroupA").len(), 2);
        assert_eq!(world.find_by_tag("Leaf").len(), 1);

        let m0 = world.world_matrix(child_id);
        assert!((m0.w_axis.x - 10.0).abs() < 1e-4);
        assert!((m0.w_axis.y - 5.0).abs() < 1e-4);

        // Mutate parent via get_mut -> child cached matrix must invalidate automatically!
        world.get_mut(parent_id).unwrap().transform.position.x = 25.0;
        let m1 = world.world_matrix(child_id);
        assert!((m1.w_axis.x - 25.0).abs() < 1e-4);
        world.get_mut(child_id).unwrap().parent = None;
        assert!(world.child_ids(parent_id).is_empty());
    }

    #[test]
    fn parent_move_invalidates_all_cached_descendants_in_a_large_subtree() {
        let mut world = World::new("WideHierarchy");
        let root = world.spawn(Entity::new("Root"));
        let mut leaves = Vec::new();
        for _ in 0..4100 {
            let mut branch = Entity::new("Branch");
            branch.parent = Some(root);
            let branch = world.spawn(branch);
            let mut leaf = Entity::new("Leaf");
            leaf.parent = Some(branch);
            leaves.push(world.spawn(leaf));
        }
        for &leaf in &leaves {
            assert_eq!(world.world_matrix(leaf).w_axis.x, 0.0);
        }
        world.drain_render_journal();
        assert!(world.set_transform(root, Transform::from_xyz(3.0, 0.0, 0.0)));
        let (dirty, removed, full) = world.drain_render_journal();
        assert_eq!(dirty.len(), 8201);
        assert!(removed.is_empty() && !full);
        for leaf in leaves {
            assert_eq!(world.world_matrix(leaf).w_axis.x, 3.0);
        }
    }

    #[test]
    fn missing_parent_can_be_restored_and_deep_hierarchies_are_not_truncated() {
        let mut world = World::new("DeepHierarchy");
        let root =
            world.spawn(Entity::new("Root").with_transform(Transform::from_xyz(1.0, 0.0, 0.0)));
        let mut tail = root;
        for _ in 0..48 {
            let mut entry = Entity::new("Link").with_transform(Transform::from_xyz(1.0, 0.0, 0.0));
            entry.parent = Some(tail);
            tail = world.spawn(entry);
        }
        assert_eq!(world.world_matrix(tail).w_axis.x, 49.0);
        world.drain_render_journal();
        let root_entity = world.despawn(root).unwrap();
        assert_eq!(world.world_matrix(tail).w_axis.x, 48.0);
        let (dirty, removed, _) = world.drain_render_journal();
        assert!(dirty.contains(&tail));
        assert_eq!(removed, [root]);
        world.spawn(root_entity);
        assert_eq!(world.world_matrix(tail).w_axis.x, 49.0);
        assert!(world.drain_render_journal().0.contains(&tail));
    }

    #[test]
    fn cycles_terminate_without_caching_a_partial_world_matrix() {
        let mut world = World::new("CyclicHierarchy");
        let root = world.spawn(Entity::new("Root"));
        let mut child = Entity::new("Child").with_transform(Transform::from_xyz(2.0, 0.0, 0.0));
        child.parent = Some(root);
        let child = world.spawn(child);
        world.get_mut(root).unwrap().parent = Some(child);
        assert_eq!(world.world_matrix(child).w_axis.x, 2.0);
        assert!(world.set_transform(root, Transform::from_xyz(3.0, 0.0, 0.0)));
        assert_eq!(world.world_matrix(root).w_axis.x, 3.0);
        world.get_mut(root).unwrap().parent = None;
        assert_eq!(world.world_matrix(child).w_axis.x, 5.0);
    }
}

/// Structural-sharing Copy-on-Write Undo/Redo stack for Editor & Multi-Agent AI operations.
/// Unchanged entities share `Arc<Entity>` across snapshots instead of deep-cloning the entire `World`!
#[derive(Clone)]
struct CowWorldSnapshot {
    level_name: String,
    entities: HashMap<EntityId, (u64, Arc<Entity>)>,
}

impl CowWorldSnapshot {
    fn capture(world: &World, prev: Option<&CowWorldSnapshot>) -> Self {
        let mut map = HashMap::with_capacity(world.entities.len());
        for (&id, ent) in &world.entities {
            let rev = world.entity_revision(id);
            if rev > 0 {
                if let Some((prev_rev, prev_arc)) = prev.and_then(|p| p.entities.get(&id)) {
                    if *prev_rev == rev {
                        map.insert(id, (rev, Arc::clone(prev_arc)));
                        continue;
                    }
                }
            }
            map.insert(id, (rev, Arc::new(ent.clone())));
        }
        Self {
            level_name: world.level_name.clone(),
            entities: map,
        }
    }

    fn apply_to(&self, target: &mut World) {
        target.level_name = self.level_name.clone();
        target.entities.clear();
        target.handles.clear();
        target.entity_revisions.clear();
        for (&id, &(rev, ref arc_ent)) in &self.entities {
            target.entities.insert(id, (**arc_ent).clone());
            target.handles.allocate_for(id);
            if rev > 0 {
                target.entity_revisions.insert(id, rev);
                target.revision_counter = target.revision_counter.max(rev);
            }
        }
        target.invalidate_caches();
    }
}

#[derive(Default)]
pub struct UndoHistory {
    undo_stack: Vec<CowWorldSnapshot>,
    redo_stack: Vec<CowWorldSnapshot>,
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
        let snap = CowWorldSnapshot::capture(world, self.undo_stack.last());
        self.push(snap);
    }

    /// Record the scene before an Inspector mutation. The old entity must keep
    /// its own revision so redo can distinguish it from the edited entity.
    pub fn push_entity_edit(&mut self, world: &World, before: Entity, before_revision: u64) {
        let mut snap = CowWorldSnapshot::capture(world, self.undo_stack.last());
        snap.entities
            .insert(before.id, (before_revision, Arc::new(before)));
        self.push(snap);
    }

    fn push(&mut self, snap: CowWorldSnapshot) {
        let max_d = self.max_depth.max(8);
        if self.undo_stack.len() >= max_d {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(snap);
        self.redo_stack.clear();
    }

    pub fn undo(&mut self, current: &mut World) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            let cur_snap = CowWorldSnapshot::capture(current, Some(&prev));
            self.redo_stack.push(cur_snap);
            prev.apply_to(current);
            return true;
        }
        false
    }

    pub fn redo(&mut self, current: &mut World) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            let cur_snap = CowWorldSnapshot::capture(current, Some(&next));
            self.undo_stack.push(cur_snap);
            next.apply_to(current);
            return true;
        }
        false
    }
}

#[cfg(test)]
mod world_accel_tests {
    use super::*;

    #[test]
    fn world_accel_handles_duplicates_renames_tags_reparenting_despawn_and_handles() {
        let mut w = World::new("AccelConsistency");
        let (p1, _) = w.spawn_with_handle(
            Entity::new("ParentA")
                .with_transform(Transform::from_xyz(10.0, 0.0, 0.0))
                .with_tag("Group1"),
        );
        let (p2, _) = w.spawn_with_handle(
            Entity::new("ParentB").with_transform(Transform::from_xyz(-5.0, 0.0, 0.0)),
        );
        let mut child_ent = Entity::new("SharedName")
            .with_transform(Transform::from_xyz(2.0, 0.0, 0.0))
            .with_tag("Dynamic");
        child_ent.parent = Some(p1);
        let (c1, h_c1) = w.spawn_with_handle(child_ent);
        let (c2, _) = w.spawn_with_handle(Entity::new("SharedName").with_tag("Dynamic"));

        // Pre-warm indexes as streaming does
        w.prepare_indexes();
        assert!(w.find_by_name("SharedName").is_some());
        assert_eq!(w.find_by_tag("Dynamic").len(), 2);
        assert!((w.world_matrix(c1).w_axis.x - 12.0).abs() < 1e-4);

        // Rename c1, change tags, reparent to p2
        {
            let e = w.get_mut(c1).unwrap();
            e.name = "RenamedChild".into();
            e.parent = Some(p2);
            e.tags.remove("Dynamic");
            e.tags.insert("Moved".into());
        }
        assert_eq!(w.find_by_name("RenamedChild").map(|e| e.id), Some(c1));
        assert_eq!(w.find_by_name("SharedName").map(|e| e.id), Some(c2));
        assert_eq!(w.find_by_tag("Dynamic").len(), 1);
        assert_eq!(w.find_by_tag("Moved").len(), 1);
        assert!((w.world_matrix(c1).w_axis.x - (-3.0)).abs() < 1e-4);

        // Despawn c1 and verify stale handle + index cleanup
        assert!(w.despawn(c1).is_some());
        assert!(w.get_by_handle(h_c1).is_none());
        assert!(w.find_by_name("RenamedChild").is_none());
        assert!(w.find_by_tag("Moved").is_empty());
    }

    #[test]
    fn world_accel_hash_collision_never_returns_wrong_entity() {
        let mut w = World::new("CollisionGuard");
        let a = w.spawn(Entity::new("AlphaEntity"));
        let b = w.spawn(Entity::new("BetaEntity"));
        w.prepare_indexes();

        // Force a synthetic hash collision in `by_name_hash` to verify exact name verification!
        let h_alpha = fnv1a_hash_str("AlphaEntity");
        {
            let mut accel = w.accel.write();
            accel
                .by_name_hash
                .insert(h_alpha, IdBucket::Multi(vec![b, a]));
        }
        let found = w
            .find_by_name("AlphaEntity")
            .expect("must find AlphaEntity despite collision");
        assert_eq!(found.id, a);
        assert_eq!(found.name, "AlphaEntity");
    }

    #[test]
    fn render_change_journal_propagates_parent_transform_to_descendants() {
        let mut w = World::new("JournalHierarchy");
        let parent =
            w.spawn(Entity::new("ParentRoot").with_transform(Transform::from_xyz(0.0, 0.0, 0.0)));
        let mut child_ent =
            Entity::new("ChildNode").with_transform(Transform::from_xyz(1.0, 0.0, 0.0));
        child_ent.parent = Some(parent);
        let child = w.spawn(child_ent);
        w.prepare_indexes();
        let _ = w.drain_render_journal(); // clear initial spawn journal

        assert!(w.set_transform(parent, Transform::from_xyz(5.0, 0.0, 0.0)));
        let (dirty, removed, full) = w.drain_render_journal();
        assert!(!full);
        assert!(removed.is_empty());
        assert!(dirty.contains(&parent), "parent must be marked dirty");
        assert!(
            dirty.contains(&child),
            "descendant must be marked dirty when parent moves"
        );
    }
}
