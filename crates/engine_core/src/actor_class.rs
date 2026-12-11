//! Unreal Engine-inspired Object / Actor Class Hierarchy, Reflection & Inheritance System.
//!
//! Root hierarchy:
//! - `Object` (base root of every reflected class)
//!   - `Actor` (can be placed/spawned in a Level; has Transform, Tags, Mobility, Components, Lifecycle)
//!     - `Pawn` (Actor that can be possessed by a Controller)
//!       - `Character` (Pawn with Capsule Collider, Skeletal Mesh, Movement Component, Jump/Sprint/HP)
//!     - `Controller` (Non-physical actor that possesses Pawns)
//!       - `PlayerController` (Handles Player Input, Camera, HUD)
//!       - `AIController` (Handles NavMesh Pathfinding & Behavior)
//!     - `GameModeBase` (Defines Default Pawn, HUD, Game Rules)
//!     - `StaticMeshActor` (Actor with StaticMeshComponent)
//!     - `CameraActor` (Actor with CameraComponent & FOV)
//!     - `PointLightActor` (Actor with Dynamic GI PointLightComponent)
//!     - `TriggerVolume` (Actor with Overlap/Trigger Box)
//!   - `ActorComponent` (Reusable modular behavior attached to any Actor)
//!     - `SceneComponent` (Component with local Transform)
//!       - `StaticMeshComponent`
//!       - `SkeletalMeshComponent`
//!       - `CameraComponent`
//!       - `PointLightComponent`
//!       - `AudioComponent`
//!     - `CharacterMovementComponent`
//!     - `HealthComponent`
//!     - `InventoryComponent`
//!   - `UserWidget` (UMG UI Widget Blueprint base class)
//!
//! Users and AI agents can subclass ANY registered class (including their own custom classes),
//! inheriting all parent properties, components, default mesh/material, and tags, while adding
//! overrides or new properties.

use crate::world::{Entity, Transform};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// Category used by the UE5 "+ Add -> Pick Parent Class" modal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClassCategory {
    /// Highlighted in the top "COMMON CLASSES" grid of the Pick Parent Class dialog.
    Common,
    /// Additional built-in engine classes in the "ALL CLASSES" hierarchy tree.
    BuiltIn,
    /// User-created or Blueprint-derived classes (also inheritable!).
    Custom,
    /// Classes registered dynamically by plugins.
    Plugin,
}

/// Typed property definition exposed in the Details panel & Blueprints.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PropertyDef {
    pub name: String,
    pub category: String,
    pub default_value: Value,
    pub tooltip: String,
}

impl PropertyDef {
    pub fn new(
        name: impl Into<String>,
        category: impl Into<String>,
        default_value: Value,
        tooltip: impl Into<String>,
    ) -> Self {
        Self {
            name: name.into(),
            category: category.into(),
            default_value,
            tooltip: tooltip.into(),
        }
    }
}

/// Method signature declared inside a UE5-style Blueprint Interface (`BPI_*`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InterfaceMethodDef {
    pub name: String,
    pub description: String,
    #[serde(default)]
    pub has_float_param: bool,
    #[serde(default)]
    pub has_string_param: bool,
    #[serde(default)]
    pub has_vec3_param: bool,
}

impl InterfaceMethodDef {
    pub fn new(name: impl Into<String>, description: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            description: description.into(),
            has_float_param: true,
            has_string_param: true,
            has_vec3_param: false,
        }
    }
}

/// Decoupled UE5 Blueprint Interface (`BPI_Interactable`, `BPI_Damageable`, etc.).
/// Allows any two Blueprints/Actors to communicate via messages without direct class dependencies.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlueprintInterfaceDef {
    pub name: String,
    pub description: String,
    pub methods: Vec<InterfaceMethodDef>,
}

/// Full definition of an Engine Class (both native C++/Rust-style base classes and Blueprint subclasses).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClassDef {
    pub name: String,
    pub parent: Option<String>,
    pub category: ClassCategory,
    pub description: String,
    pub icon: String,
    /// Accent color `[r, g, b]` used in the Pick Parent Class card & Content Browser badge.
    pub color: [u8; 3],
    /// Whether this class can be placed directly into a 3D Level (true for Actor & its subclasses).
    pub placeable: bool,
    /// Whether this class is an attachable component (ActorComponent & its subclasses).
    pub is_component: bool,
    /// Optional default mesh asset when spawned into the World.
    pub default_mesh: Option<String>,
    /// Optional default material name when spawned into the World.
    pub default_material: Option<String>,
    /// Optional default scale when spawned into the World.
    pub default_scale: [f32; 3],
    /// Default attached sub-components (e.g. Character has CapsuleComponent, SkeletalMeshComponent, CharacterMovementComponent).
    pub default_components: Vec<String>,
    /// Properties declared directly on this class (children automatically inherit parent properties).
    pub properties: Vec<PropertyDef>,
    /// Blueprint Interfaces (`BPI_*`) implemented by this class (inherited by all subclasses!).
    #[serde(default)]
    pub implemented_interfaces: Vec<String>,
    /// Optional Blueprint graph name associated with this class.
    pub blueprint_name: Option<String>,
    /// Content Browser folder where this class asset lives (e.g. "Blueprints", "Classes").
    pub folder: String,
}

impl ClassDef {
    pub fn new(
        name: impl Into<String>,
        parent: Option<&str>,
        category: ClassCategory,
        description: impl Into<String>,
    ) -> Self {
        Self {
            name: name.into(),
            parent: parent.map(|s| s.to_string()),
            category,
            description: description.into(),
            icon: "A".into(),
            color: [66, 135, 245],
            placeable: true,
            is_component: false,
            default_mesh: None,
            default_material: None,
            default_scale: [1.0, 1.0, 1.0],
            default_components: Vec::new(),
            properties: Vec::new(),
            implemented_interfaces: Vec::new(),
            blueprint_name: None,
            folder: "Blueprints".into(),
        }
    }
}

/// Central Unreal-style Class Reflection, Inheritance & Blueprint Interface Registry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClassRegistry {
    pub classes: BTreeMap<String, ClassDef>,
    #[serde(default)]
    pub interfaces: BTreeMap<String, BlueprintInterfaceDef>,
}

impl Default for ClassRegistry {
    fn default() -> Self {
        Self::with_builtin_classes()
    }
}

impl ClassRegistry {
    /// Creates a registry pre-populated with the full Unreal Engine class hierarchy.
    pub fn with_builtin_classes() -> Self {
        let mut reg = Self {
            classes: BTreeMap::new(),
            interfaces: Self::default_interfaces(),
        };

        // 1. UObject — Root of everything
        let mut object = ClassDef::new(
            "Object",
            None,
            ClassCategory::BuiltIn,
            "Base class of all engine objects. Provides reflection, serialization, and lifecycle.",
        );
        object.icon = "O".into();
        object.color = [140, 145, 160];
        object.placeable = false;
        object.properties.push(PropertyDef::new(
            "bCanEverTick",
            "Tick",
            json!(true),
            "Whether this object updates every frame.",
        ));
        reg.register(object);

        // 2. AActor — Mother class of all placeable Level objects
        let mut actor = ClassDef::new(
            "Actor",
            Some("Object"),
            ClassCategory::Common,
            "An Actor is an object that can be placed or spawned in the world.",
        );
        actor.icon = "A".into();
        actor.color = [56, 140, 235];
        actor.placeable = true;
        actor.default_mesh = Some("cube".into());
        actor.default_material = Some("default".into());
        actor.default_components = vec!["SceneComponent".into()];
        actor.properties = vec![
            PropertyDef::new(
                "bHiddenInGame",
                "Rendering",
                json!(false),
                "Hide actor during gameplay.",
            ),
            PropertyDef::new(
                "bReplicates",
                "Replication",
                json!(false),
                "Replicate actor across network.",
            ),
            PropertyDef::new(
                "InitialLifeSpan",
                "Actor",
                json!(0.0),
                "Seconds before auto-destroy (0 = infinite).",
            ),
            PropertyDef::new(
                "Mobility",
                "Transform",
                json!("Movable"),
                "Static, Stationary, or Movable.",
            ),
        ];
        reg.register(actor);

        // 3. APawn — Possessable Actor
        let mut pawn = ClassDef::new(
            "Pawn",
            Some("Actor"),
            ClassCategory::Common,
            "A Pawn is an Actor that can be 'possessed' and receive input from a Controller.",
        );
        pawn.icon = "P".into();
        pawn.color = [72, 175, 115];
        pawn.placeable = true;
        pawn.default_mesh = Some("sphere".into());
        pawn.default_material = Some("plastic".into());
        pawn.default_components = vec!["FloatingPawnMovement".into()];
        pawn.properties = vec![
            PropertyDef::new(
                "AutoPossessPlayer",
                "Pawn",
                json!("Disabled"),
                "Auto-possess by Player0 on BeginPlay.",
            ),
            PropertyDef::new(
                "BaseEyeHeight",
                "Camera",
                json!(1.6),
                "Base eye height above collision center (m).",
            ),
            PropertyDef::new(
                "bUseControllerRotationYaw",
                "Pawn",
                json!(true),
                "Inherit Yaw from Controller.",
            ),
        ];
        reg.register(pawn);

        // 4. ACharacter — Humanoid / Bipedal Pawn with Movement & Health
        let mut character = ClassDef::new(
            "Character",
            Some("Pawn"),
            ClassCategory::Common,
            "A Character is a type of Pawn that includes the ability to walk, sprint, jump, and play skeletal animations.",
        );
        character.icon = "C".into();
        character.color = [55, 195, 140];
        character.placeable = true;
        character.default_mesh = Some("SK_Mannequin".into());
        character.default_material = Some("metal".into());
        character.default_scale = [1.0, 1.0, 1.0];
        character.default_components = vec![
            "CapsuleComponent".into(),
            "SkeletalMeshComponent".into(),
            "CharacterMovementComponent".into(),
            "HealthComponent".into(),
        ];
        character.properties = vec![
            PropertyDef::new(
                "MaxWalkSpeed",
                "CharacterMovement",
                json!(5.5),
                "Maximum walking speed (m/s).",
            ),
            PropertyDef::new(
                "SprintMultiplier",
                "CharacterMovement",
                json!(1.75),
                "Sprint speed multiplier.",
            ),
            PropertyDef::new(
                "JumpZVelocity",
                "CharacterMovement",
                json!(6.2),
                "Initial vertical jump velocity.",
            ),
            PropertyDef::new("MaxHealth", "Gameplay", json!(100.0), "Maximum hit points."),
            PropertyDef::new("Health", "Gameplay", json!(100.0), "Current hit points."),
        ];
        reg.register(character);

        // 5. AController -> APlayerController & AAIController
        let mut controller = ClassDef::new(
            "Controller",
            Some("Actor"),
            ClassCategory::BuiltIn,
            "Controllers are non-physical actors that can possess a Pawn to control its actions.",
        );
        controller.icon = "Ct".into();
        controller.color = [180, 130, 60];
        controller.placeable = false;
        reg.register(controller);

        let mut player_ctrl = ClassDef::new(
            "PlayerController",
            Some("Controller"),
            ClassCategory::Common,
            "A Player Controller is an Actor responsible for controlling a Pawn used by the player.",
        );
        player_ctrl.icon = "PC".into();
        player_ctrl.color = [215, 148, 52];
        player_ctrl.placeable = false;
        player_ctrl.default_mesh = None;
        player_ctrl.properties = vec![
            PropertyDef::new(
                "bShowMouseCursor",
                "Input",
                json!(false),
                "Display hardware cursor during PIE.",
            ),
            PropertyDef::new(
                "ControlScheme",
                "Input",
                json!("ThirdPerson"),
                "ThirdPerson, FirstPerson, or Tank.",
            ),
            PropertyDef::new(
                "MouseSensitivity",
                "Input",
                json!(1.0),
                "Camera look sensitivity.",
            ),
        ];
        reg.register(player_ctrl);

        let mut ai_ctrl = ClassDef::new(
            "AIController",
            Some("Controller"),
            ClassCategory::BuiltIn,
            "AI Controller drives NPC Pawns using NavMesh A* pathfinding and behavior logic.",
        );
        ai_ctrl.icon = "AI".into();
        ai_ctrl.color = [195, 95, 210];
        ai_ctrl.placeable = false;
        ai_ctrl.properties = vec![
            PropertyDef::new(
                "SightRadius",
                "Perception",
                json!(18.0),
                "AI detection radius in meters.",
            ),
            PropertyDef::new(
                "PatrolSpeed",
                "Navigation",
                json!(3.0),
                "Movement speed while patrolling.",
            ),
        ];
        reg.register(ai_ctrl);

        // 6. AGameModeBase
        let mut game_mode = ClassDef::new(
            "GameModeBase",
            Some("Actor"),
            ClassCategory::Common,
            "Game Mode Base defines the game being played, its rules, scoring, and default Pawn/HUD classes.",
        );
        game_mode.icon = "GM".into();
        game_mode.color = [210, 78, 78];
        game_mode.placeable = false;
        game_mode.properties = vec![
            PropertyDef::new(
                "DefaultPawnClass",
                "Classes",
                json!("Character"),
                "Default Pawn class spawned for players.",
            ),
            PropertyDef::new(
                "PlayerControllerClass",
                "Classes",
                json!("PlayerController"),
                "Default PlayerController class.",
            ),
            PropertyDef::new(
                "HUDClass",
                "Classes",
                json!("UserWidget"),
                "Default HUD widget class.",
            ),
            PropertyDef::new(
                "GameStateClass",
                "Classes",
                json!("Actor"),
                "Default GameState class.",
            ),
        ];
        reg.register(game_mode);

        // 6b. APlayerStart (first-class UE5 PlayerStart actor class)
        let mut player_start = ClassDef::new(
            "PlayerStart",
            Some("Actor"),
            ClassCategory::Common,
            "Indicates a world location and rotation where the player spawns when the level starts.",
        );
        player_start.icon = "PS".into();
        player_start.color = [68, 178, 232];
        player_start.placeable = true;
        player_start.default_components = vec!["CapsuleComponent".into(), "ArrowComponent".into()];
        player_start.properties = vec![
            PropertyDef::new(
                "PlayerStartTag",
                "PlayerStart",
                json!("Default"),
                "Optional tag to match specific spawn points.",
            ),
            PropertyDef::new(
                "bAutoSpawnPlayer",
                "PlayerStart",
                json!(true),
                "Automatically spawn the DefaultPawnClass here on BeginPlay.",
            ),
        ];
        reg.register(player_start);

        // 6c. UGameInstance (Global Singleton persisting across all level transitions)
        let mut game_instance = ClassDef::new(
            "GameInstance",
            Some("Object"),
            ClassCategory::Common,
            "Global Singleton persisting across all scenes/levels. Stores global variables of any type (Bool, Int, Float, String, Vec3, Struct, ObjectRef).",
        );
        game_instance.icon = "GI".into();
        game_instance.color = [46, 184, 168];
        game_instance.placeable = false;
        game_instance.folder = "Blueprints".into();
        game_instance.properties = vec![
            PropertyDef::new(
                "bPersistAcrossLevels",
                "Singleton",
                json!(true),
                "Keep all stored variables alive across OpenLevel transitions.",
            ),
            PropertyDef::new(
                "ActiveSaveSlot",
                "Persistence",
                json!("Slot_01"),
                "Active global save slot identifier.",
            ),
        ];
        reg.register(game_instance);

        // 6d. UGameInstanceSubsystem (Modular Singleton Subsystems attached to Global GameInstance)
        let mut gi_sub = ClassDef::new(
            "GameInstanceSubsystem",
            Some("Object"),
            ClassCategory::Common,
            "Modular singleton subsystem automatically created with the Global GameInstance (e.g., SaveSubsystem, QuestSubsystem, AudioSubsystem).",
        );
        gi_sub.icon = "GIS".into();
        gi_sub.color = [72, 162, 224];
        gi_sub.placeable = false;
        gi_sub.folder = "Blueprints".into();
        gi_sub.properties = vec![PropertyDef::new(
            "bAutoInitialize",
            "Subsystem",
            json!(true),
            "Initialize automatically when the Global GameInstance starts.",
        )];
        reg.register(gi_sub);

        // 7. Additional Placeable Actor Subclasses
        let mut sm_actor = ClassDef::new(
            "StaticMeshActor",
            Some("Actor"),
            ClassCategory::BuiltIn,
            "An Actor displaying a static 3D mesh with PBR material and optional physics.",
        );
        sm_actor.icon = "SM".into();
        sm_actor.color = [80, 165, 220];
        sm_actor.default_mesh = Some("cube".into());
        sm_actor.default_material = Some("wood".into());
        sm_actor.default_components = vec!["StaticMeshComponent".into()];
        sm_actor.properties = vec![
            PropertyDef::new(
                "bSimulatePhysics",
                "Physics",
                json!(false),
                "Enable Rapier3D rigid body simulation.",
            ),
            PropertyDef::new("MassKg", "Physics", json!(25.0), "Mass in kilograms."),
        ];
        reg.register(sm_actor);

        let mut cam_actor = ClassDef::new(
            "CameraActor",
            Some("Actor"),
            ClassCategory::BuiltIn,
            "A Camera Actor for fixed camera angles (e.g. Resident Evil), cutscenes, or security feeds.",
        );
        cam_actor.icon = "Cm".into();
        cam_actor.color = [110, 120, 225];
        cam_actor.default_mesh = Some("cube".into());
        cam_actor.default_material = Some("iron".into());
        cam_actor.default_scale = [0.4, 0.3, 0.5];
        cam_actor.default_components = vec!["CameraComponent".into()];
        cam_actor.properties = vec![
            PropertyDef::new(
                "FieldOfView",
                "Camera",
                json!(60.0),
                "Vertical FOV in degrees.",
            ),
            PropertyDef::new(
                "bFixedPreRenderedCamera",
                "Camera",
                json!(false),
                "Use as RE-style fixed camera.",
            ),
        ];
        reg.register(cam_actor);

        let mut light_actor = ClassDef::new(
            "PointLightActor",
            Some("Actor"),
            ClassCategory::BuiltIn,
            "Dynamic GI Point Light Actor casting real-time illumination into the scene.",
        );
        light_actor.icon = "Lt".into();
        light_actor.color = [245, 200, 75];
        light_actor.default_mesh = Some("sphere".into());
        light_actor.default_material = Some("default".into());
        light_actor.default_scale = [0.35, 0.35, 0.35];
        light_actor.default_components = vec!["PointLightComponent".into()];
        light_actor.properties = vec![
            PropertyDef::new("Intensity", "Light", json!(5.0), "Light intensity."),
            PropertyDef::new(
                "AttenuationRadius",
                "Light",
                json!(18.0),
                "Influence radius in meters.",
            ),
            PropertyDef::new(
                "LightColor",
                "Light",
                json!([1.0, 0.9, 0.7]),
                "RGB light color.",
            ),
        ];
        reg.register(light_actor);

        let mut trigger = ClassDef::new(
            "TriggerVolume",
            Some("Actor"),
            ClassCategory::BuiltIn,
            "Invisible overlap volume that fires Blueprint/Hook events when a Pawn enters.",
        );
        trigger.icon = "Tr".into();
        trigger.color = [235, 130, 50];
        trigger.default_mesh = Some("cube".into());
        trigger.default_material = Some("glass".into());
        trigger.default_scale = [2.5, 2.0, 2.5];
        trigger.properties = vec![
            PropertyDef::new(
                "OnEnterHook",
                "Trigger",
                json!("trigger.entered"),
                "Hook fired when an actor enters.",
            ),
            PropertyDef::new("bTriggerOnce", "Trigger", json!(false), "Fire only once."),
        ];
        reg.register(trigger);

        // 8. Components Hierarchy (UActorComponent -> USceneComponent -> ...)
        let mut actor_comp = ClassDef::new(
            "ActorComponent",
            Some("Object"),
            ClassCategory::Common,
            "An ActorComponent is a reusable component that can be added to any Actor.",
        );
        actor_comp.icon = "Ac".into();
        actor_comp.color = [105, 165, 210];
        actor_comp.placeable = false;
        actor_comp.is_component = true;
        actor_comp.properties = vec![PropertyDef::new(
            "bAutoActivate",
            "Activation",
            json!(true),
            "Activate component automatically on BeginPlay.",
        )];
        reg.register(actor_comp);

        let mut scene_comp = ClassDef::new(
            "SceneComponent",
            Some("ActorComponent"),
            ClassCategory::Common,
            "A SceneComponent has a transform and supports attachment, but has no rendering or collision capabilities.",
        );
        scene_comp.icon = "Sc".into();
        scene_comp.color = [135, 190, 225];
        scene_comp.placeable = false;
        scene_comp.is_component = true;
        scene_comp.properties = vec![PropertyDef::new(
            "RelativeLocation",
            "Transform",
            json!([0.0, 0.0, 0.0]),
            "Local offset relative to parent.",
        )];
        reg.register(scene_comp);

        for (cname, cparent, cdesc) in [
            (
                "StaticMeshComponent",
                "SceneComponent",
                "Renders a static 3D mesh asset.",
            ),
            (
                "SkeletalMeshComponent",
                "SceneComponent",
                "Renders a rigged, animated skeletal mesh.",
            ),
            (
                "CameraComponent",
                "SceneComponent",
                "Provides a viewpoint into the 3D world.",
            ),
            (
                "PointLightComponent",
                "SceneComponent",
                "Emits dynamic GI light in all directions.",
            ),
            (
                "AudioComponent",
                "SceneComponent",
                "Plays MetaSound spatial audio.",
            ),
            (
                "CapsuleComponent",
                "SceneComponent",
                "Capsule collision shape for Characters.",
            ),
            (
                "CharacterMovementComponent",
                "ActorComponent",
                "Handles walking, jumping, gravity, and slopes.",
            ),
            (
                "HealthComponent",
                "ActorComponent",
                "Tracks HP, damage, and death hooks.",
            ),
            (
                "InventoryComponent",
                "ActorComponent",
                "Stores items and slots for an Actor.",
            ),
        ] {
            let mut c = ClassDef::new(cname, Some(cparent), ClassCategory::BuiltIn, cdesc);
            c.icon = "Cp".into();
            c.color = [115, 155, 185];
            c.placeable = false;
            c.is_component = true;
            reg.register(c);
        }

        // 9. UMG UserWidget
        let mut widget = ClassDef::new(
            "UserWidget",
            Some("Object"),
            ClassCategory::BuiltIn,
            "Base class for UMG UI Widgets (HUDs, Menus, Inventory Modals).",
        );
        widget.icon = "UI".into();
        widget.color = [160, 105, 225];
        widget.placeable = false;
        widget.folder = "UI".into();
        reg.register(widget);

        reg
    }

    pub fn register(&mut self, def: ClassDef) {
        self.classes.insert(def.name.clone(), def);
    }

    pub fn get(&self, name: &str) -> Option<&ClassDef> {
        self.classes.get(name)
    }

    pub fn get_mut(&mut self, name: &str) -> Option<&mut ClassDef> {
        self.classes.get_mut(name)
    }

    /// Returns the inheritance chain from `class_name` up to `Object`, e.g.
    /// `["BP_Hero", "Character", "Pawn", "Actor", "Object"]`.
    pub fn inheritance_chain(&self, class_name: &str) -> Vec<String> {
        let mut chain = Vec::new();
        let mut cursor = Some(class_name.to_string());
        let mut guard = 0;
        while let Some(curr) = cursor {
            if guard > 32 || chain.contains(&curr) {
                break;
            }
            chain.push(curr.clone());
            cursor = self.classes.get(&curr).and_then(|c| c.parent.clone());
            guard += 1;
        }
        chain
    }

    /// Checks whether `class_name` is `ancestor` or inherits from `ancestor` (like UE's `IsA<AActor>()`).
    pub fn is_a(&self, class_name: &str, ancestor: &str) -> bool {
        self.inheritance_chain(class_name)
            .iter()
            .any(|c| c == ancestor)
    }

    /// Direct children of `parent_name` (or root classes if `None`), sorted alphabetically.
    pub fn children_of(&self, parent_name: Option<&str>) -> Vec<&ClassDef> {
        self.classes
            .values()
            .filter(|c| c.parent.as_deref() == parent_name)
            .collect()
    }

    /// Returns the Common Classes shown in the top grid of the UE5 Pick Parent Class modal.
    pub fn common_classes(&self) -> Vec<&ClassDef> {
        let order = [
            "Actor",
            "Pawn",
            "Character",
            "PlayerController",
            "GameModeBase",
            "PlayerStart",
            "GameInstance",
            "GameInstanceSubsystem",
            "ActorComponent",
            "SceneComponent",
        ];
        let mut out = Vec::new();
        for name in order {
            if let Some(c) = self.classes.get(name) {
                out.push(c);
            }
        }
        for c in self.classes.values() {
            if c.category == ClassCategory::Common && !order.contains(&c.name.as_str()) {
                out.push(c);
            }
        }
        out
    }

    /// Collects all inherited + own properties from root (`Object`) down to `class_name`
    /// (child properties override parent properties of the same name).
    pub fn resolved_properties(&self, class_name: &str) -> Vec<(String, PropertyDef)> {
        let mut chain = self.inheritance_chain(class_name);
        chain.reverse(); // Object -> Actor -> Pawn -> Character -> BP_Hero
        let mut map: BTreeMap<String, (String, PropertyDef)> = BTreeMap::new();
        let mut order: Vec<String> = Vec::new();
        for cname in chain {
            if let Some(def) = self.classes.get(&cname) {
                for prop in &def.properties {
                    if !map.contains_key(&prop.name) {
                        order.push(prop.name.clone());
                    }
                    map.insert(prop.name.clone(), (cname.clone(), prop.clone()));
                }
            }
        }
        order.into_iter().filter_map(|k| map.remove(&k)).collect()
    }

    /// Collects all inherited + own default components from root down to `class_name`.
    pub fn resolved_components(&self, class_name: &str) -> Vec<String> {
        let mut chain = self.inheritance_chain(class_name);
        chain.reverse();
        let mut comps = Vec::new();
        for cname in chain {
            if let Some(def) = self.classes.get(&cname) {
                for c in &def.default_components {
                    if !comps.contains(c) {
                        comps.push(c.clone());
                    }
                }
            }
        }
        comps
    }

    /// Resolves the inherited default mesh, material, and scale for spawning an instance.
    pub fn resolved_visuals(&self, class_name: &str) -> (Option<String>, Option<String>, [f32; 3]) {
        let chain = self.inheritance_chain(class_name);
        let mut mesh = None;
        let mut mat = None;
        let mut scale = [1.0, 1.0, 1.0];
        let mut found_scale = false;
        for cname in chain {
            if let Some(def) = self.classes.get(&cname) {
                if mesh.is_none() && def.default_mesh.is_some() {
                    mesh = def.default_mesh.clone();
                }
                if mat.is_none() && def.default_material.is_some() {
                    mat = def.default_material.clone();
                }
                if !found_scale && def.default_scale != [1.0, 1.0, 1.0] {
                    scale = def.default_scale;
                    found_scale = true;
                }
            }
        }
        (mesh, mat, scale)
    }

    /// Creates and registers a new subclass inheriting from `parent_name` (UE5 "+ Add -> Blueprint Class").
    pub fn create_subclass(
        &mut self,
        name: impl Into<String>,
        parent_name: &str,
        description: impl Into<String>,
        folder: impl Into<String>,
        with_blueprint: bool,
    ) -> anyhow::Result<ClassDef> {
        let name = name.into();
        if name.trim().is_empty() {
            anyhow::bail!("Class name cannot be empty");
        }
        if self.classes.contains_key(&name) {
            anyhow::bail!("Class '{}' already exists", name);
        }
        let parent = self
            .classes
            .get(parent_name)
            .ok_or_else(|| anyhow::anyhow!("Parent class '{}' not found", parent_name))?
            .clone();

        let is_actor = self.is_a(parent_name, "Actor");
        let is_comp = self.is_a(parent_name, "ActorComponent");

        let mut def = ClassDef::new(
            name.clone(),
            Some(parent_name),
            ClassCategory::Custom,
            description,
        );
        def.icon = parent.icon.clone();
        def.color = parent.color;
        def.placeable = is_actor && parent.placeable;
        def.is_component = is_comp;
        def.default_mesh = parent.default_mesh.clone();
        def.default_material = parent.default_material.clone();
        def.default_scale = parent.default_scale;
        def.folder = folder.into();
        if with_blueprint {
            def.blueprint_name = Some(name);
        }

        self.register(def.clone());
        Ok(def)
    }

    /// Built-in Game-Dev Blueprint Interfaces (UE5 BPI style).
    pub fn default_interfaces() -> BTreeMap<String, BlueprintInterfaceDef> {
        let mut map = BTreeMap::new();
        for bpi in [
            BlueprintInterfaceDef {
                name: "BPI_Interactable".into(),
                description: "Interazione disaccoppiata (porte, oggetti, leve, macchine da scrivere, NPC).".into(),
                methods: vec![
                    InterfaceMethodDef::new("OnInteract", "Chiamato quando il giocatore interagisce (es. tasto E)."),
                    InterfaceMethodDef::new("GetInteractPrompt", "Restituisce il testo del prompt HUD di interazione."),
                ],
            },
            BlueprintInterfaceDef {
                name: "BPI_Damageable".into(),
                description: "Gestione danni, armature e morte senza dipendere dalla classe del nemico o player.".into(),
                methods: vec![
                    InterfaceMethodDef::new("ApplyDamage", "Applica danno (Float = quantità, String = tipo danno)."),
                    InterfaceMethodDef::new("OnDeath", "Notifica che l'entità ha raggiunto 0 HP."),
                ],
            },
            BlueprintInterfaceDef {
                name: "BPI_Triggerable".into(),
                description: "Attivazione generica di trappole, luci, ascensori, porte e zone telecamera.".into(),
                methods: vec![
                    InterfaceMethodDef::new("OnTriggerEnter", "Attivato quando un Actor entra nella zona."),
                    InterfaceMethodDef::new("OnTriggerExit", "Attivato quando un Actor esce dalla zona."),
                ],
            },
            BlueprintInterfaceDef {
                name: "BPI_Saveable".into(),
                description: "Salvataggio e ripristino stato persistente per qualsiasi Actor del livello.".into(),
                methods: vec![
                    InterfaceMethodDef::new("OnSaveState", "Serializza lo stato dell'Actor nello slot di salvataggio."),
                    InterfaceMethodDef::new("OnLoadState", "Ripristina lo stato salvato al caricamento."),
                ],
            },
            BlueprintInterfaceDef {
                name: "BPI_InventoryItem".into(),
                description: "Oggetti raccoglibili, consumabili ed equipaggiabili (armi, cure, chiavi).".into(),
                methods: vec![
                    InterfaceMethodDef::new("OnPickup", "Chiamato quando l'oggetto viene raccolto."),
                    InterfaceMethodDef::new("OnUse", "Chiamato quando il giocatore usa l'oggetto dall'inventario."),
                ],
            },
        ] {
            map.insert(bpi.name.clone(), bpi);
        }
        map
    }

    /// Registers a new custom Blueprint Interface (`BPI_*`).
    pub fn register_interface(&mut self, bpi: BlueprintInterfaceDef) {
        self.interfaces.insert(bpi.name.clone(), bpi);
    }

    /// Safely changes the parent class of `class_name`, preventing inheritance cycles.
    pub fn reparent_class(&mut self, class_name: &str, new_parent: &str) -> anyhow::Result<()> {
        if class_name == new_parent {
            anyhow::bail!("A class cannot inherit from itself");
        }
        if !self.classes.contains_key(new_parent) {
            anyhow::bail!("Parent class '{}' not found", new_parent);
        }
        // Prevent cycles: new_parent must NOT already inherit from class_name!
        if self.is_a(new_parent, class_name) {
            anyhow::bail!(
                "Inheritance cycle detected: '{}' already inherits from '{}'",
                new_parent,
                class_name
            );
        }
        if let Some(def) = self.classes.get_mut(class_name) {
            def.parent = Some(new_parent.to_string());
        } else {
            let mut def = ClassDef::new(
                class_name,
                Some(new_parent),
                ClassCategory::Custom,
                "Blueprint Class",
            );
            def.blueprint_name = Some(class_name.to_string());
            self.register(def);
        }
        Ok(())
    }

    /// Synchronizes a Blueprint's implemented interfaces into its ClassDef (auto-registering if needed).
    pub fn set_class_interfaces(
        &mut self,
        class_name: &str,
        parent_class: &str,
        interfaces: &[String],
    ) {
        if !self.classes.contains_key(class_name) {
            let parent = if self.classes.contains_key(parent_class) {
                Some(parent_class)
            } else {
                Some("Actor")
            };
            let mut def =
                ClassDef::new(class_name, parent, ClassCategory::Custom, "Blueprint Class");
            def.blueprint_name = Some(class_name.to_string());
            self.register(def);
        }
        if let Some(def) = self.classes.get_mut(class_name) {
            def.implemented_interfaces = interfaces.to_vec();
        }
    }

    /// Returns ALL Blueprint Interfaces implemented by `class_name` AND any of its ancestor classes!
    pub fn resolved_interfaces(&self, class_name: &str) -> Vec<String> {
        let mut out = Vec::new();
        for cname in self.inheritance_chain(class_name) {
            if let Some(def) = self.classes.get(&cname) {
                for iface in &def.implemented_interfaces {
                    if !out.contains(iface) {
                        out.push(iface.clone());
                    }
                }
            }
        }
        out
    }

    /// Checks whether `class_name` (or any parent class in its hierarchy) implements `interface_name`.
    pub fn implements_interface(&self, class_name: &str, interface_name: &str) -> bool {
        self.resolved_interfaces(class_name)
            .iter()
            .any(|i| i.eq_ignore_ascii_case(interface_name))
    }

    /// Spawns a live `Entity` instance of any placeable class, populating its `class_name`,
    /// inherited default components, inherited properties, mesh/material, and tags.
    pub fn instantiate_entity(
        &self,
        class_name: &str,
        instance_name: impl Into<String>,
        position: Vec3,
    ) -> anyhow::Result<Entity> {
        if !self.classes.contains_key(class_name) {
            anyhow::bail!("Class '{}' is not registered", class_name);
        }
        let (mesh, mat, scale) = self.resolved_visuals(class_name);
        let comps = self.resolved_components(class_name);
        let props = self.resolved_properties(class_name);

        let mut ent = Entity::new(instance_name)
            .with_class(class_name)
            .with_transform(Transform {
                position,
                scale: Vec3::from_array(scale),
                ..Default::default()
            })
            .with_tag(class_name);

        if let (Some(m), Some(mt)) = (mesh, mat) {
            ent = ent.with_mesh(m, mt);
        } else if let Some(m) = self.resolved_visuals(class_name).0 {
            ent = ent.with_mesh(m, "default");
        }

        // Attach inherited components
        for c in comps {
            ent.components
                .entry(c)
                .or_insert_with(|| json!({ "active": true }));
        }

        // Attach inherited class properties bag
        let mut prop_map = serde_json::Map::new();
        for (_owner, p) in props {
            prop_map.insert(p.name, p.default_value);
        }
        ent.components
            .insert("_Properties".into(), Value::Object(prop_map));

        Ok(ent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ue5_actor_class_inheritance_and_instantiation() {
        let mut reg = ClassRegistry::with_builtin_classes();

        // Check built-in UE5 inheritance chain
        assert_eq!(
            reg.inheritance_chain("Character"),
            vec!["Character", "Pawn", "Actor", "Object"]
        );
        assert!(reg.is_a("Character", "Actor"));
        assert!(reg.is_a("Character", "Pawn"));
        assert!(reg.is_a("Character", "Object"));
        assert!(!reg.is_a("ActorComponent", "Actor"));

        // Create a custom subclass of Character (like BP_Hero)
        let hero = reg
            .create_subclass(
                "BP_Hero",
                "Character",
                "Playable Hero Character",
                "Blueprints",
                true,
            )
            .unwrap();
        assert!(hero.placeable);
        assert_eq!(hero.parent.as_deref(), Some("Character"));

        // Subclass a custom class (multi-level user inheritance: BP_BossHero -> BP_Hero -> Character -> Pawn -> Actor -> Object)
        reg.create_subclass("BP_BossHero", "BP_Hero", "Boss variant", "Blueprints", true)
            .unwrap();
        assert!(reg.is_a("BP_BossHero", "BP_Hero"));
        assert!(reg.is_a("BP_BossHero", "Actor"));

        // Spawn an Entity instance and verify inherited components & properties
        let ent = reg
            .instantiate_entity("BP_BossHero", "Boss_01", Vec3::new(1.0, 2.0, 3.0))
            .unwrap();
        assert_eq!(ent.class_name, "BP_BossHero");
        assert!(ent.components.contains_key("CharacterMovementComponent"));
        assert!(ent.components.contains_key("SkeletalMeshComponent"));
        assert!(ent.components.contains_key("SceneComponent"));
        let props = ent.components.get("_Properties").unwrap();
        assert_eq!(
            props.get("MaxWalkSpeed").and_then(|v| v.as_f64()),
            Some(5.5)
        );
        assert_eq!(
            props.get("bHiddenInGame").and_then(|v| v.as_bool()),
            Some(false)
        );

        // Verify Blueprint Interface inheritance & cycle-safe reparenting!
        reg.set_class_interfaces(
            "BP_Hero",
            "Character",
            &["BPI_Damageable".into(), "BPI_Interactable".into()],
        );
        assert!(reg.implements_interface("BP_Hero", "BPI_Damageable"));
        assert!(reg.implements_interface("BP_BossHero", "BPI_Damageable"));
        assert!(reg.implements_interface("BP_BossHero", "BPI_Interactable"));
        assert!(!reg.implements_interface("BP_BossHero", "BPI_Saveable"));
        // Cycle detection: BP_Hero cannot reparent to its own child BP_BossHero!
        assert!(reg.reparent_class("BP_Hero", "BP_BossHero").is_err());
    }
}
