//! First-class UE5 Blueprint Components (`components.rs`).
//! Defines `BlueprintComponentKind`, `BlueprintComponent`, and automatic class-aware default component sets.

use serde::{Deserialize, Serialize};

/// UE5 Blueprint Component Type (editable in the Blueprint Components tree, Details, and 3D Viewport!).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BlueprintComponentKind {
    SceneRoot,
    Camera,
    SpringArm,
    PointLight,
    SpotLight,
    BoxTrigger,
    SphereTrigger,
    CapsuleCollision,
    StaticMesh,
    SkeletalMesh,
    Audio,
    Arrow,
    PreRenderedPlate,
    /// Reusable UE5 ActorComponent / SceneComponent Blueprint attached to this Blueprint (`asset_path` holds its BP class name).
    CustomBlueprintComponent,
}

impl BlueprintComponentKind {
    pub fn display_name(self) -> &'static str {
        match self {
            Self::SceneRoot => "Scene Root",
            Self::Camera => "Camera",
            Self::SpringArm => "Spring Arm",
            Self::PointLight => "Point Light",
            Self::SpotLight => "Spot Light",
            Self::BoxTrigger => "Box Collision / Trigger",
            Self::SphereTrigger => "Sphere Collision / Trigger",
            Self::CapsuleCollision => "Capsule Collision",
            Self::StaticMesh => "Static Mesh",
            Self::SkeletalMesh => "Skeletal Mesh",
            Self::Audio => "Audio Component",
            Self::Arrow => "Arrow Component",
            Self::PreRenderedPlate => "Pre-Rendered Plate",
            Self::CustomBlueprintComponent => "Custom Blueprint Component",
        }
    }

    pub fn default_base_name(self) -> &'static str {
        match self {
            Self::SceneRoot => "DefaultSceneRoot",
            Self::Camera => "Camera",
            Self::SpringArm => "SpringArm",
            Self::PointLight => "PointLight",
            Self::SpotLight => "SpotLight",
            Self::BoxTrigger => "BoxTrigger",
            Self::SphereTrigger => "SphereTrigger",
            Self::CapsuleCollision => "CapsuleCollision",
            Self::StaticMesh => "StaticMesh",
            Self::SkeletalMesh => "SkeletalMesh",
            Self::Audio => "Audio",
            Self::Arrow => "Arrow",
            Self::PreRenderedPlate => "PreRenderedPlate",
            Self::CustomBlueprintComponent => "CustomComponent",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::SceneRoot => "◎",
            Self::Camera => "📷",
            Self::SpringArm => "⤢",
            Self::PointLight => "💡",
            Self::SpotLight => "🔦",
            Self::BoxTrigger => "▢",
            Self::SphereTrigger => "◯",
            Self::CapsuleCollision => "⬭",
            Self::StaticMesh => "🧊",
            Self::SkeletalMesh => "🦴",
            Self::Audio => "🔊",
            Self::Arrow => "➔",
            Self::PreRenderedPlate => "🖼",
            Self::CustomBlueprintComponent => "🧩",
        }
    }

    /// All addable UE5 component types shown in the Blueprint "+ Add" menu.
    pub fn addable_kinds() -> &'static [Self] {
        &[
            Self::Camera,
            Self::SpringArm,
            Self::PointLight,
            Self::SpotLight,
            Self::BoxTrigger,
            Self::SphereTrigger,
            Self::CapsuleCollision,
            Self::StaticMesh,
            Self::SkeletalMesh,
            Self::Audio,
            Self::Arrow,
            Self::PreRenderedPlate,
        ]
    }
}

/// First-class UE5 Blueprint Component attached to a Blueprint Class.
/// Selectable in the Components hierarchy AND directly in the 3D Blueprint Viewport with Move/Rotate/Scale gizmos.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlueprintComponent {
    pub id: u64,
    pub name: String,
    pub kind: BlueprintComponentKind,
    #[serde(default)]
    pub parent_id: Option<u64>,
    #[serde(default)]
    pub location: [f32; 3],
    #[serde(default)]
    pub rotation_deg: [f32; 3],
    #[serde(default = "default_unit_scale")]
    pub scale: [f32; 3],
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default = "default_comp_color")]
    pub color: [f32; 3],
    #[serde(default = "default_intensity")]
    pub intensity: f32,
    #[serde(default = "default_radius")]
    pub radius: f32,
    #[serde(default = "default_fov")]
    pub fov_degrees: f32,
    #[serde(default = "default_arm_length")]
    pub arm_length: f32,
    #[serde(default = "default_extents")]
    pub extents: [f32; 3],
    #[serde(default)]
    pub asset_path: String,
    #[serde(default)]
    pub material_name: String,
}

fn default_unit_scale() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}
fn default_true() -> bool {
    true
}
fn default_comp_color() -> [f32; 3] {
    [1.0, 0.85, 0.55]
}
fn default_intensity() -> f32 {
    2.5
}
fn default_radius() -> f32 {
    1.15
}
fn default_fov() -> f32 {
    55.0
}
fn default_arm_length() -> f32 {
    1.85
}
fn default_extents() -> [f32; 3] {
    [1.0, 0.9, 1.0]
}

impl BlueprintComponent {
    pub fn new(
        id: u64,
        name: impl Into<String>,
        kind: BlueprintComponentKind,
        parent_id: Option<u64>,
    ) -> Self {
        let (location, rotation_deg, color, radius, fov, arm, extents, asset) = match kind {
            BlueprintComponentKind::SceneRoot => (
                [0.0, 0.0, 0.0],
                [0.0, 0.0, 0.0],
                [0.7, 0.75, 0.85],
                0.2,
                55.0,
                0.0,
                [0.2, 0.2, 0.2],
                "",
            ),
            BlueprintComponentKind::Camera => (
                [0.0, 1.55, 1.4],
                [0.0, 0.0, 0.0],
                [0.45, 0.82, 1.0],
                0.3,
                55.0,
                0.0,
                [0.3, 0.2, 0.4],
                "",
            ),
            BlueprintComponentKind::SpringArm => (
                [0.0, 1.42, 0.0],
                [-12.0, 0.0, 0.0],
                [0.92, 0.28, 0.28],
                0.15,
                55.0,
                1.85,
                [0.1, 0.1, 1.85],
                "",
            ),
            BlueprintComponentKind::PointLight => (
                [0.0, 1.2, 0.0],
                [0.0, 0.0, 0.0],
                [1.0, 0.78, 0.32],
                1.25,
                55.0,
                0.0,
                [0.25, 0.25, 0.25],
                "",
            ),
            BlueprintComponentKind::SpotLight => (
                [0.0, 1.6, 0.0],
                [-35.0, 0.0, 0.0],
                [1.0, 0.92, 0.70],
                2.2,
                42.0,
                0.0,
                [0.3, 0.3, 0.3],
                "",
            ),
            BlueprintComponentKind::BoxTrigger => (
                [0.0, 0.9, 0.0],
                [0.0, 0.0, 0.0],
                [0.96, 0.65, 0.20],
                1.0,
                55.0,
                0.0,
                [1.0, 0.9, 1.0],
                "",
            ),
            BlueprintComponentKind::SphereTrigger => (
                [0.0, 0.9, 0.0],
                [0.0, 0.0, 0.0],
                [0.30, 0.88, 0.52],
                1.15,
                55.0,
                0.0,
                [1.0, 1.0, 1.0],
                "",
            ),
            BlueprintComponentKind::CapsuleCollision => (
                [0.0, 0.92, 0.0],
                [0.0, 0.0, 0.0],
                [0.28, 0.85, 1.0],
                0.38,
                55.0,
                0.88,
                [0.38, 0.88, 0.38],
                "",
            ),
            BlueprintComponentKind::StaticMesh => (
                [0.0, 0.5, 0.0],
                [0.0, 0.0, 0.0],
                [0.78, 0.82, 0.90],
                0.5,
                55.0,
                0.0,
                [0.5, 0.5, 0.5],
                "cube",
            ),
            BlueprintComponentKind::SkeletalMesh => (
                [0.0, 0.0, 0.0],
                [0.0, 0.0, 0.0],
                [0.82, 0.86, 0.94],
                0.5,
                55.0,
                0.0,
                [0.4, 0.9, 0.4],
                "",
            ),
            BlueprintComponentKind::Audio => (
                [0.0, 1.1, 0.0],
                [0.0, 0.0, 0.0],
                [0.68, 0.52, 0.98],
                1.1,
                55.0,
                0.0,
                [0.25, 0.25, 0.25],
                "",
            ),
            BlueprintComponentKind::Arrow => (
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0],
                [0.32, 0.96, 0.50],
                0.8,
                55.0,
                1.1,
                [0.2, 0.2, 1.0],
                "",
            ),
            BlueprintComponentKind::PreRenderedPlate => (
                [0.0, 1.15, -0.95],
                [0.0, 0.0, 0.0],
                [0.32, 0.72, 1.0],
                1.0,
                55.0,
                0.0,
                [1.25, 0.88, 0.03],
                "",
            ),
            BlueprintComponentKind::CustomBlueprintComponent => (
                [0.0, 0.0, 0.0],
                [0.0, 0.0, 0.0],
                [0.92, 0.56, 0.22],
                1.0,
                55.0,
                0.0,
                [0.35, 0.35, 0.35],
                "",
            ),
        };
        Self {
            id,
            name: name.into(),
            kind,
            parent_id,
            location,
            rotation_deg,
            scale: [1.0, 1.0, 1.0],
            visible: true,
            color,
            intensity: 2.5,
            radius,
            fov_degrees: fov,
            arm_length: arm,
            extents,
            asset_path: asset.into(),
            material_name: "default".into(),
        }
    }
}

/// Builds UE5-style default Components for a Blueprint Class based on its name.
pub fn default_components_for_blueprint(bp_name: &str) -> Vec<BlueprintComponent> {
    let lower = bp_name.to_lowercase();
    let mut comps = vec![BlueprintComponent::new(
        1,
        "DefaultSceneRoot",
        BlueprintComponentKind::SceneRoot,
        None,
    )];

    if lower.contains("firstperson") || lower.contains("fps") {
        comps.push(BlueprintComponent::new(
            2,
            "CapsuleComponent",
            BlueprintComponentKind::CapsuleCollision,
            Some(1),
        ));
        let mut cam = BlueprintComponent::new(
            3,
            "FirstPersonCamera",
            BlueprintComponentKind::Camera,
            Some(2),
        );
        cam.location = [0.0, 1.55, 0.0];
        cam.fov_degrees = 75.0;
        comps.push(cam);
    } else if lower.contains("survivor") {
        comps.push(BlueprintComponent::new(
            2,
            "CapsuleComponent",
            BlueprintComponentKind::CapsuleCollision,
            Some(1),
        ));
        comps.push(BlueprintComponent::new(
            3,
            "SkeletalMeshComponent",
            BlueprintComponentKind::SkeletalMesh,
            Some(2),
        ));
        let mut flash = BlueprintComponent::new(
            4,
            "FlashlightSpotComponent",
            BlueprintComponentKind::SpotLight,
            Some(2),
        );
        flash.location = [0.16, 1.38, 0.24];
        flash.rotation_deg = [-6.0, 180.0, 0.0];
        flash.color = [1.0, 0.95, 0.86];
        flash.intensity = 9.5;
        flash.fov_degrees = 60.0;
        flash.radius = 16.0;
        comps.push(flash);
        let mut dagger_sock = BlueprintComponent::new(
            5,
            "RightHandWeaponSocket",
            BlueprintComponentKind::Arrow,
            Some(2),
        );
        dagger_sock.location = [0.24, 1.12, 0.22];
        comps.push(dagger_sock);
    } else if lower.contains("thirdperson")
        || lower.contains("character")
        || (lower.contains("player") && !lower.contains("start"))
    {
        comps.push(BlueprintComponent::new(
            2,
            "CapsuleComponent",
            BlueprintComponentKind::CapsuleCollision,
            Some(1),
        ));
        comps.push(BlueprintComponent::new(
            3,
            "SkeletalMeshComponent",
            BlueprintComponentKind::SkeletalMesh,
            Some(2),
        ));
        let mut boom =
            BlueprintComponent::new(4, "CameraBoom", BlueprintComponentKind::SpringArm, Some(2));
        boom.location = [0.0, 1.42, 0.0];
        boom.arm_length = 1.95;
        comps.push(boom);
        let mut cam =
            BlueprintComponent::new(5, "FollowCamera", BlueprintComponentKind::Camera, Some(4));
        cam.location = [0.35, 1.80, 1.85];
        cam.rotation_deg = [-11.0, 10.0, 0.0];
        comps.push(cam);
    } else if lower.contains("zombie") {
        comps.push(BlueprintComponent::new(
            2,
            "CapsuleComponent",
            BlueprintComponentKind::CapsuleCollision,
            Some(1),
        ));
        comps.push(BlueprintComponent::new(
            3,
            "SkeletalMeshComponent",
            BlueprintComponentKind::SkeletalMesh,
            Some(2),
        ));
        let mut sense = BlueprintComponent::new(
            4,
            "AggroSphere",
            BlueprintComponentKind::SphereTrigger,
            Some(1),
        );
        sense.radius = 1.35;
        comps.push(sense);
    } else if lower.contains("lantern") || lower.contains("light") {
        let mut light = BlueprintComponent::new(
            2,
            "PointLightComponent",
            BlueprintComponentKind::PointLight,
            Some(1),
        );
        light.location = [0.0, 1.15, 0.0];
        light.radius = 1.25;
        comps.push(light);
    } else if lower.contains("camerazone") || lower.contains("trigger") {
        let mut trig = BlueprintComponent::new(
            2,
            "BoxTriggerComponent",
            BlueprintComponentKind::BoxTrigger,
            Some(1),
        );
        trig.location = [0.0, 0.90, 0.0];
        trig.extents = [1.05, 0.90, 1.05];
        comps.push(trig);
        let mut cam = BlueprintComponent::new(
            3,
            "FixedCameraComponent",
            BlueprintComponentKind::Camera,
            Some(1),
        );
        cam.location = [1.45, 1.75, 1.45];
        cam.rotation_deg = [-20.0, 45.0, 0.0];
        comps.push(cam);
    } else if lower.contains("prerenderedlevelmanager") || lower.contains("levelmanager") {
        let mut cam = BlueprintComponent::new(
            2,
            "PreRenderedCineCam",
            BlueprintComponentKind::Camera,
            Some(1),
        );
        cam.location = [0.0, 1.15, 1.45];
        comps.push(cam);
        let mut plate = BlueprintComponent::new(
            3,
            "PreRenderedPlate",
            BlueprintComponentKind::PreRenderedPlate,
            Some(1),
        );
        plate.location = [0.0, 1.15, -0.95];
        comps.push(plate);
    } else if lower.contains("pickup") {
        comps.push(BlueprintComponent::new(
            2,
            "StaticMeshComponent",
            BlueprintComponentKind::StaticMesh,
            Some(1),
        ));
        comps.push(BlueprintComponent::new(
            3,
            "SphereTriggerComponent",
            BlueprintComponentKind::SphereTrigger,
            Some(1),
        ));
    } else if lower.contains("jumppad") {
        comps.push(BlueprintComponent::new(
            2,
            "PadMesh",
            BlueprintComponentKind::StaticMesh,
            Some(1),
        ));
        comps.push(BlueprintComponent::new(
            3,
            "LaunchTrigger",
            BlueprintComponentKind::BoxTrigger,
            Some(1),
        ));
        let mut arr =
            BlueprintComponent::new(4, "LaunchDirection", BlueprintComponentKind::Arrow, Some(1));
        arr.location = [0.0, 1.0, 0.0];
        arr.rotation_deg = [90.0, 0.0, 0.0];
        comps.push(arr);
    } else if lower.contains("door") {
        comps.push(BlueprintComponent::new(
            2,
            "DoorMesh",
            BlueprintComponentKind::StaticMesh,
            Some(1),
        ));
        let mut trig = BlueprintComponent::new(
            3,
            "InteractionTrigger",
            BlueprintComponentKind::BoxTrigger,
            Some(1),
        );
        trig.location = [0.0, 0.95, 0.95];
        trig.extents = [0.95, 0.95, 0.65];
        comps.push(trig);
    } else if lower.contains("typewriter") || lower.contains("save") {
        comps.push(BlueprintComponent::new(
            2,
            "TypewriterMesh",
            BlueprintComponentKind::StaticMesh,
            Some(1),
        ));
        comps.push(BlueprintComponent::new(
            3,
            "SaveAreaSphere",
            BlueprintComponentKind::SphereTrigger,
            Some(1),
        ));
    } else if lower.contains("pillar") {
        comps.push(BlueprintComponent::new(
            2,
            "PillarMesh",
            BlueprintComponentKind::StaticMesh,
            Some(1),
        ));
        comps.push(BlueprintComponent::new(
            3,
            "HitCollider",
            BlueprintComponentKind::BoxTrigger,
            Some(1),
        ));
    } else if lower.contains("playerstart") || lower.contains("player_start") {
        comps.push(BlueprintComponent::new(
            2,
            "CapsuleComponent",
            BlueprintComponentKind::CapsuleCollision,
            Some(1),
        ));
        let mut arr = BlueprintComponent::new(
            3,
            "SpawnForwardArrow",
            BlueprintComponentKind::Arrow,
            Some(1),
        );
        arr.location = [0.0, 1.0, 0.0];
        comps.push(arr);
    } else {
        comps.push(BlueprintComponent::new(
            2,
            "StaticMeshComponent",
            BlueprintComponentKind::StaticMesh,
            Some(1),
        ));
    }
    comps
}
