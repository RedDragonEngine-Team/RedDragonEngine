//! High-Level Rapid Game Creation & Composition API (Mandato 12 §10–§18, §20, §33).
//!
//! Orchestrates the existing authoritative engine systems (`EngineContext`, `World`, `PhysicsWorld`,
//! `GameSession`, `CapabilitySet`, `VehicleController`, `DialogueGraph`, `Inventory`) with
//! progressive complexity (Level 1 presets -> Level 2 overrides -> Level 3 custom composition)
//! and ZERO duplicated runtime code or per-frame abstraction overhead.

use crate::collision::ObstacleBox;
use crate::session::{GameSession, SessionInputState, SessionMode};
use crate::vehicle::{VehicleKind, VehicleSpec};
use engine_core::capabilities::{CapabilitySet, UnifiedApiRegistry};
use engine_core::perf_budget::FramePacingConfig;
use engine_core::world::{Entity, EntityId, Transform};
use engine_core::EngineContext;
use engine_physics::{BodyKind, ColliderShapeDesc, PhysicsWorld, RigidBodyDesc};
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Reusable declarative preset descriptor (Mandato 12 §18, §20).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntityPreset {
    pub id: String,
    pub category: String,
    pub mesh: String,
    pub material: String,
    pub scale: [f32; 3],
    pub capabilities: CapabilitySet,
    pub tags: Vec<String>,
    pub max_health: f32,
    pub mass_kg: f32,
    pub dynamic_body: bool,
}

/// Inspectable, data-driven preset library shared across Rust, Editor, CLI & MCP (Mandato 12 §20).
#[derive(Debug, Clone)]
pub struct PresetLibrary {
    presets: BTreeMap<String, EntityPreset>,
}

impl Default for PresetLibrary {
    fn default() -> Self {
        Self::with_engine_defaults()
    }
}

impl PresetLibrary {
    pub fn with_engine_defaults() -> Self {
        let mut lib = Self {
            presets: BTreeMap::new(),
        };
        let defaults = [
            EntityPreset {
                id: "character.third_person".into(),
                category: "Character".into(),
                mesh: "cube".into(),
                material: "default".into(),
                scale: [0.6, 1.8, 0.5],
                capabilities: CapabilitySet::new(
                    CapabilitySet::CONTROLLABLE
                        | CapabilitySet::DAMAGEABLE
                        | CapabilitySet::HEALABLE
                        | CapabilitySet::ANIMATABLE
                        | CapabilitySet::OFFENSIVE
                        | CapabilitySet::SAVEABLE,
                ),
                tags: vec!["Character".into(), "Player".into()],
                max_health: 100.0,
                mass_kg: 75.0,
                dynamic_body: false,
            },
            EntityPreset {
                id: "character.npc_civilian".into(),
                category: "Character".into(),
                mesh: "cube".into(),
                material: "wood".into(),
                scale: [0.6, 1.75, 0.5],
                capabilities: CapabilitySet::new(
                    CapabilitySet::DAMAGEABLE | CapabilitySet::TALKABLE | CapabilitySet::ANIMATABLE,
                ),
                tags: vec!["Character".into(), "NPC".into()],
                max_health: 60.0,
                mass_kg: 70.0,
                dynamic_body: false,
            },
            EntityPreset {
                id: "character.enemy_melee".into(),
                category: "Character".into(),
                mesh: "cube".into(),
                material: "metal".into(),
                scale: [0.7, 1.85, 0.6],
                capabilities: CapabilitySet::new(
                    CapabilitySet::DAMAGEABLE
                        | CapabilitySet::OFFENSIVE
                        | CapabilitySet::ANIMATABLE,
                ),
                tags: vec!["Character".into(), "Enemy".into()],
                max_health: 120.0,
                mass_kg: 85.0,
                dynamic_body: false,
            },
            EntityPreset {
                id: "vehicle.sedan".into(),
                category: "Vehicle".into(),
                mesh: "cube".into(),
                material: "metal".into(),
                scale: [1.9, 1.4, 4.4],
                capabilities: CapabilitySet::new(
                    CapabilitySet::DRIVABLE
                        | CapabilitySet::INTERACTABLE
                        | CapabilitySet::DAMAGEABLE
                        | CapabilitySet::SAVEABLE,
                ),
                tags: vec!["Vehicle".into()],
                max_health: 500.0,
                mass_kg: 1350.0,
                dynamic_body: true,
            },
            EntityPreset {
                id: "prop.destructible_crate".into(),
                category: "Prop".into(),
                mesh: "cube".into(),
                material: "wood".into(),
                scale: [1.0, 1.0, 1.0],
                capabilities: CapabilitySet::new(
                    CapabilitySet::DAMAGEABLE
                        | CapabilitySet::DESTRUCTIBLE
                        | CapabilitySet::CARRYABLE,
                ),
                tags: vec!["Prop".into(), "Destructible".into()],
                max_health: 35.0,
                mass_kg: 22.0,
                dynamic_body: true,
            },
            EntityPreset {
                id: "prop.destructible_glass".into(),
                category: "Prop".into(),
                mesh: "cube".into(),
                material: "glass".into(),
                scale: [2.0, 2.2, 0.12],
                capabilities: CapabilitySet::new(
                    CapabilitySet::DAMAGEABLE | CapabilitySet::DESTRUCTIBLE,
                ),
                tags: vec!["Prop".into(), "Destructible".into()],
                max_health: 10.0,
                mass_kg: 15.0,
                dynamic_body: true,
            },
            EntityPreset {
                id: "interactable.locked_door".into(),
                category: "Interactable".into(),
                mesh: "cube".into(),
                material: "wood".into(),
                scale: [1.1, 2.2, 0.14],
                capabilities: CapabilitySet::new(
                    CapabilitySet::INTERACTABLE
                        | CapabilitySet::OPENABLE
                        | CapabilitySet::LOCKABLE
                        | CapabilitySet::SAVEABLE,
                ),
                tags: vec!["Interactable".into(), "Door".into()],
                max_health: 200.0,
                mass_kg: 40.0,
                dynamic_body: false,
            },
            EntityPreset {
                id: "item.weapon_melee".into(),
                category: "Item".into(),
                mesh: "cube".into(),
                material: "metal".into(),
                scale: [0.15, 0.15, 1.1],
                capabilities: CapabilitySet::new(
                    CapabilitySet::EQUIPABLE
                        | CapabilitySet::COLLECTIBLE
                        | CapabilitySet::OFFENSIVE
                        | CapabilitySet::INTERACTABLE,
                ),
                tags: vec!["Item".into(), "Weapon".into()],
                max_health: 100.0,
                mass_kg: 2.5,
                dynamic_body: false,
            },
        ];
        for p in defaults {
            lib.presets.insert(p.id.clone(), p);
        }
        lib
    }

    pub fn get(&self, id: &str) -> Option<&EntityPreset> {
        self.presets.get(id)
    }

    pub fn register(&mut self, preset: EntityPreset) {
        self.presets.insert(preset.id.clone(), preset);
    }

    pub fn len(&self) -> usize {
        self.presets.len()
    }

    pub fn is_empty(&self) -> bool {
        self.presets.is_empty()
    }
}

/// High-level runtime application container assembled by `GameAppBuilder` (Mandato 12 §14).
pub struct GameApp {
    pub name: String,
    pub ctx: EngineContext,
    pub session: GameSession,
    pub physics: PhysicsWorld,
    pub presets: PresetLibrary,
    pub api_registry: UnifiedApiRegistry,
    pub pacing: FramePacingConfig,
    pub obstacles: Vec<ObstacleBox>,
    pub enabled_plugins: Vec<String>,
}

impl GameApp {
    /// Steps the unified fixed-timestep gameplay + physics session cleanly at any render FPS.
    pub fn step(&mut self, input: &SessionInputState, render_dt: f32) -> u32 {
        let steps =
            self.session
                .step_player_gameplay_fixed(&self.ctx, input, &self.obstacles, render_dt);
        if steps > 0 {
            self.physics
                .step(&self.ctx, self.session.fixed_dt * steps as f32);
        }
        steps
    }
}

/// Progressive-complexity builder for creating a complete playable `GameApp` in ~4 lines (Mandato 12 §14).
pub struct GameAppBuilder {
    name: String,
    mode: SessionMode,
    pacing: FramePacingConfig,
    plugins: Vec<String>,
    add_default_floor: bool,
}

impl GameAppBuilder {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            mode: SessionMode::Standalone,
            pacing: FramePacingConfig::default(),
            plugins: Vec::new(),
            add_default_floor: true,
        }
    }

    /// Level 1 preset: minimal playable app with unlimited FPS and default ground floor.
    pub fn minimal(name: impl Into<String>) -> Self {
        Self::new(name)
    }

    pub fn with_mode(mut self, mode: SessionMode) -> Self {
        self.mode = mode;
        self
    }

    pub fn with_pacing(mut self, pacing: FramePacingConfig) -> Self {
        self.pacing = pacing;
        self
    }

    pub fn with_plugin(mut self, plugin_id: impl Into<String>) -> Self {
        self.plugins.push(plugin_id.into());
        self
    }

    pub fn without_default_floor(mut self) -> Self {
        self.add_default_floor = false;
        self
    }

    pub fn build(self) -> GameApp {
        let ctx = EngineContext::new();
        ctx.logger.set_stdout(false);
        ctx.world.write().level_name = self.name.clone();
        let mut physics = PhysicsWorld::default();
        let mut obstacles = Vec::new();
        if self.add_default_floor {
            let floor_id = ctx.world.write().spawn(
                Entity::new("GroundFloor")
                    .with_mesh("plane", "default")
                    .with_transform(Transform::from_xyz(0.0, 0.0, 0.0)),
            );
            physics.add_body(
                floor_id,
                Vec3::new(0.0, -0.5, 0.0),
                Quat::IDENTITY,
                &RigidBodyDesc {
                    kind: BodyKind::Static,
                    shape: ColliderShapeDesc::Box {
                        half_extents: [100.0, 0.5, 100.0],
                    },
                    ..Default::default()
                },
            );
            obstacles.push(ObstacleBox {
                min: Vec3::new(-100.0, -1.0, -100.0),
                max: Vec3::new(100.0, 0.0, 100.0),
            });
        }
        GameApp {
            name: self.name,
            ctx,
            session: GameSession::new(self.mode),
            physics,
            presets: PresetLibrary::with_engine_defaults(),
            api_registry: UnifiedApiRegistry::with_core_operations(),
            pacing: self.pacing,
            obstacles,
            enabled_plugins: self.plugins,
        }
    }
}

/// Universal Object Builder composing entities directly into `World` + `PhysicsWorld` (Mandato 12 §15).
pub struct ObjectBuilder {
    name: String,
    mesh: String,
    material: String,
    transform: Transform,
    capabilities: CapabilitySet,
    tags: Vec<String>,
    parent: Option<EntityId>,
    health: Option<f32>,
    dynamic_mass_kg: Option<f32>,
    static_collider: bool,
    extra_components: Vec<(String, serde_json::Value)>,
}

impl ObjectBuilder {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            mesh: "cube".into(),
            material: "default".into(),
            transform: Transform::default(),
            capabilities: CapabilitySet::default(),
            tags: Vec::new(),
            parent: None,
            health: None,
            dynamic_mass_kg: None,
            static_collider: false,
            extra_components: Vec::new(),
        }
    }

    pub fn from_preset(name: impl Into<String>, preset: &EntityPreset) -> Self {
        Self {
            name: name.into(),
            mesh: preset.mesh.clone(),
            material: preset.material.clone(),
            transform: Transform {
                position: Vec3::ZERO,
                rotation: Quat::IDENTITY,
                scale: Vec3::from_array(preset.scale),
            },
            capabilities: preset.capabilities,
            tags: preset.tags.clone(),
            parent: None,
            health: Some(preset.max_health),
            dynamic_mass_kg: if preset.dynamic_body {
                Some(preset.mass_kg)
            } else {
                None
            },
            static_collider: !preset.dynamic_body,
            extra_components: Vec::new(),
        }
    }

    pub fn mesh(mut self, mesh: impl Into<String>, material: impl Into<String>) -> Self {
        self.mesh = mesh.into();
        self.material = material.into();
        self
    }

    pub fn at(mut self, pos: Vec3) -> Self {
        self.transform.position = pos;
        self
    }

    pub fn scale(mut self, s: Vec3) -> Self {
        self.transform.scale = s;
        self
    }

    pub fn parent(mut self, parent: EntityId) -> Self {
        self.parent = Some(parent);
        self
    }

    pub fn capability(mut self, flag: u32) -> Self {
        self.capabilities.insert(flag);
        self
    }

    pub fn tag(mut self, tag: impl Into<String>) -> Self {
        self.tags.push(tag.into());
        self
    }

    pub fn health(mut self, max_hp: f32) -> Self {
        self.health = Some(max_hp);
        self.capabilities.insert(CapabilitySet::DAMAGEABLE);
        self
    }

    pub fn dynamic_body(mut self, mass_kg: f32) -> Self {
        self.dynamic_mass_kg = Some(mass_kg);
        self.static_collider = false;
        self
    }

    pub fn static_collider(mut self) -> Self {
        self.static_collider = true;
        self.dynamic_mass_kg = None;
        self
    }

    pub fn component(mut self, key: impl Into<String>, val: serde_json::Value) -> Self {
        self.extra_components.push((key.into(), val));
        self
    }

    pub fn spawn(self, app: &mut GameApp) -> EntityId {
        let mut ent = Entity::new(self.name)
            .with_mesh(self.mesh, self.material)
            .with_transform(self.transform);
        ent.capabilities = self.capabilities;
        ent.parent = self.parent;
        for t in self.tags {
            ent.tags.insert(t);
        }
        if let Some(hp) = self.health {
            ent.components.insert(
                "Health".into(),
                serde_json::json!({ "current": hp, "max": hp }),
            );
        }
        for (k, v) in self.extra_components {
            ent.components.insert(k, v);
        }
        let half = (self.transform.scale.abs() * 0.5).max(Vec3::splat(0.1));
        let id = app.ctx.world.write().spawn(ent);
        if let Some(mass) = self.dynamic_mass_kg {
            app.physics.add_body(
                id,
                self.transform.position,
                self.transform.rotation,
                &RigidBodyDesc {
                    kind: BodyKind::Dynamic,
                    shape: ColliderShapeDesc::Box {
                        half_extents: half.to_array(),
                    },
                    mass,
                    ..Default::default()
                },
            );
        } else if self.static_collider {
            app.physics.add_body(
                id,
                self.transform.position,
                self.transform.rotation,
                &RigidBodyDesc {
                    kind: BodyKind::Static,
                    shape: ColliderShapeDesc::Box {
                        half_extents: half.to_array(),
                    },
                    ..Default::default()
                },
            );
            app.obstacles.push(ObstacleBox {
                min: self.transform.position - half,
                max: self.transform.position + half,
            });
        }
        id
    }
}

/// Species-agnostic Universal Character Builder (Mandato 12 §16).
pub struct CharacterBuilder {
    inner: ObjectBuilder,
    is_player: bool,
}

impl CharacterBuilder {
    pub fn third_person_player(name: impl Into<String>) -> Self {
        let presets = PresetLibrary::with_engine_defaults();
        let p = presets.get("character.third_person").unwrap();
        Self {
            inner: ObjectBuilder::from_preset(name, p),
            is_player: true,
        }
    }

    pub fn npc(name: impl Into<String>) -> Self {
        let presets = PresetLibrary::with_engine_defaults();
        let p = presets.get("character.npc_civilian").unwrap();
        Self {
            inner: ObjectBuilder::from_preset(name, p),
            is_player: false,
        }
    }

    pub fn enemy(name: impl Into<String>) -> Self {
        let presets = PresetLibrary::with_engine_defaults();
        let p = presets.get("character.enemy_melee").unwrap();
        Self {
            inner: ObjectBuilder::from_preset(name, p),
            is_player: false,
        }
    }

    pub fn at(mut self, pos: Vec3) -> Self {
        self.inner = self.inner.at(pos);
        self
    }

    pub fn health(mut self, hp: f32) -> Self {
        self.inner = self.inner.health(hp);
        self
    }

    pub fn capability(mut self, flag: u32) -> Self {
        self.inner = self.inner.capability(flag);
        self
    }

    pub fn spawn(self, app: &mut GameApp) -> EntityId {
        let pos = self.inner.transform.position;
        let id = self.inner.spawn(app);
        if self.is_player {
            app.session.player.controller.position = pos;
        }
        id
    }
}

/// Universal Vehicle Builder composing drivable vehicles with preset physics (Mandato 12 §15–§16, §20).
pub struct VehicleBuilder {
    name: String,
    kind: VehicleKind,
    position: Vec3,
}

impl VehicleBuilder {
    pub fn new(name: impl Into<String>, kind: VehicleKind) -> Self {
        Self {
            name: name.into(),
            kind,
            position: Vec3::new(0.0, 0.7, 0.0),
        }
    }

    pub fn at(mut self, pos: Vec3) -> Self {
        self.position = pos;
        self
    }

    pub fn spawn(self, app: &mut GameApp) -> EntityId {
        let spec = VehicleSpec::preset(self.kind);
        ObjectBuilder::new(self.name)
            .mesh("cube", "metal")
            .at(self.position)
            .scale(Vec3::new(1.9, 1.4, 4.4))
            .dynamic_body(spec.mass_kg.max(250.0))
            .capability(CapabilitySet::DRIVABLE | CapabilitySet::INTERACTABLE | CapabilitySet::DAMAGEABLE)
            .tag("Vehicle")
            .component("VehicleSpec", serde_json::json!({ "kind": format!("{:?}", self.kind), "max_speed_mps": spec.max_speed_mps }))
            .spawn(app)
    }
}

/// Single authoritative Universal Gameplay API façade (Mandato 12 §17).
/// Operates purely via `CapabilitySet` without knowing concrete game/item/character types.
pub struct GameplayApi;

impl GameplayApi {
    /// Applies damage to ANY entity possessing `CapabilitySet::DAMAGEABLE`.
    /// Returns remaining health, or `None` if entity does not exist or is not Damageable.
    pub fn apply_damage(app: &mut GameApp, target: EntityId, amount: f32) -> Option<f32> {
        let mut w = app.ctx.world.write();
        let ent = w.get_mut(target)?;
        if !ent.has_capability(CapabilitySet::DAMAGEABLE) {
            return None;
        }
        let cur = ent
            .components
            .get("Health")
            .and_then(|v| v.get("current"))
            .and_then(|v| v.as_f64())
            .unwrap_or(100.0) as f32;
        let max = ent
            .components
            .get("Health")
            .and_then(|v| v.get("max"))
            .and_then(|v| v.as_f64())
            .unwrap_or(100.0) as f32;
        let rem = (cur - amount.max(0.0)).max(0.0);
        ent.components.insert(
            "Health".into(),
            serde_json::json!({ "current": rem, "max": max }),
        );
        if rem <= 0.0 && ent.has_capability(CapabilitySet::DESTRUCTIBLE) {
            ent.active = false;
        }
        Some(rem)
    }

    /// Triggers contextual interaction on ANY entity possessing `CapabilitySet::INTERACTABLE`.
    pub fn interact(app: &mut GameApp, target: EntityId) -> bool {
        let mut w = app.ctx.world.write();
        let Some(ent) = w.get_mut(target) else {
            return false;
        };
        if !ent.has_capability(CapabilitySet::INTERACTABLE) {
            return false;
        }
        if ent.has_capability(CapabilitySet::OPENABLE) {
            let open = ent
                .components
                .get("OpenState")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            ent.components
                .insert("OpenState".into(), serde_json::json!(!open));
        }
        true
    }

    /// Mounts the session player into ANY entity possessing `CapabilitySet::DRIVABLE`.
    pub fn enter_vehicle(app: &mut GameApp, vehicle: EntityId) -> bool {
        let is_drivable = app
            .ctx
            .world
            .read()
            .get(vehicle)
            .map(|e| e.has_capability(CapabilitySet::DRIVABLE))
            .unwrap_or(false);
        if is_drivable {
            app.session.player.in_vehicle = true;
            true
        } else {
            false
        }
    }

    pub fn exit_vehicle(app: &mut GameApp) {
        app.session.player.in_vehicle = false;
    }

    /// Saves the current authoritative World to JSON (for any Saveable session).
    pub fn save_world_json(app: &GameApp) -> Result<String, String> {
        serde_json::to_string(&*app.ctx.world.read()).map_err(|e| e.to_string())
    }

    /// Restores the authoritative World from JSON.
    pub fn load_world_json(app: &mut GameApp, json_str: &str) -> Result<usize, String> {
        let restored: engine_core::world::World =
            serde_json::from_str(json_str).map_err(|e| e.to_string())?;
        let count = restored.entities.len();
        *app.ctx.world.write() = restored;
        app.ctx.world.read().prepare_indexes();
        Ok(count)
    }
}
