//! Complete AAA-Grade 3D Physics Engine (powered by Rapier3D).
//!
//! Features:
//! - Rigid Bodies: Static, Dynamic, Kinematic with Mass, Friction, Restitution, Linear/Angular Damping,
//!   Gravity Scale, CCD (Continuous Collision Detection), Axis Locks, and Collision Layers.
//! - Colliders: Box, Sphere, Capsule, Cylinder, Cone, Exact `TriMesh` from `MeshData`, and `Sensor` Triggers.
//! - Physical Material Coupling: auto-derives density, friction, and bounciness from `engine_core::material::Material`.
//! - Constraints & Joints: `Fixed`, `Revolute` (Hinge), `Spherical` (Ball-and-Socket), `Prismatic` (Slider), `Spring`.
//! - Gameplay Forces: Linear Force/Impulse, Torque/Angular Impulse, `apply_radial_explosion`, and Water `Buoyancy`.
//! - Spatial Queries: `raycast`, `overlap_sphere`.
//! - Decoupled Hooks: `physics.impact`, `physics.trigger_enter`, `physics.trigger_exit`, `physics.explosion`.
//! - Time Scale (Bullet-Time Slow Motion / Fast Forward).

pub mod advanced_colliders;
pub mod character;
pub mod collider_baking;
pub mod collision_system;
pub mod destruction;
pub mod dragon_physics;
pub mod fluids_thermal;
pub mod hair_cloth;
pub mod impact;
pub mod material_physics;
pub mod materials;
pub mod precision;
pub mod prefab;
pub mod queries;
pub mod ragdoll;
pub mod sim_lod;
pub mod simulation;
pub mod structural_destruction;
#[cfg(test)]
mod tests_precision;
#[cfg(test)]
mod tests_validation;
pub mod vehicle;
pub mod voronoi_fracture;
pub mod xpbd;

use engine_core::hooks::core_hooks;
use engine_core::material::Material;
use engine_core::mesh::MeshData;
use engine_core::world::EntityId;
use engine_core::EngineContext;
use glam::{Quat, Vec3};
use rapier3d::control::{CharacterAutostep, CharacterLength, KinematicCharacterController};
use rapier3d::pipeline::{ContactModificationContext, PhysicsHooks};
use rapier3d::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BodyKind {
    Static,
    Dynamic,
    Kinematic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PhysicsLayer {
    Default = 1,
    Player = 2,
    Enemy = 4,
    Projectile = 8,
    Trigger = 16,
    Debris = 32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ColliderShapeDesc {
    Box { half_extents: [f32; 3] },
    Sphere { radius: f32 },
    CapsuleY { half_height: f32, radius: f32 },
    CylinderY { half_height: f32, radius: f32 },
    ConeY { half_height: f32, radius: f32 },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum JointKind {
    Fixed,
    Revolute {
        axis: [f32; 3],
    },
    Spherical,
    Prismatic {
        axis: [f32; 3],
    },
    Spring {
        rest_length: f32,
        stiffness: f32,
        damping: f32,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RigidBodyDesc {
    pub kind: BodyKind,
    pub shape: ColliderShapeDesc,
    pub mass: f32,
    pub friction: f32,
    pub restitution: f32,
    #[serde(default = "default_contact_force_threshold_n")]
    pub contact_force_threshold_n: f32,
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub gravity_scale: f32,
    pub ccd_enabled: bool,
    pub is_sensor: bool,
    pub lock_rotations: bool,
    pub lock_translations: bool,
    pub layer: PhysicsLayer,
}

fn default_contact_force_threshold_n() -> f32 {
    100.0
}

impl Default for RigidBodyDesc {
    fn default() -> Self {
        Self {
            kind: BodyKind::Dynamic,
            shape: ColliderShapeDesc::Box {
                half_extents: [0.5, 0.5, 0.5],
            },
            mass: 10.0,
            friction: 0.6,
            restitution: 0.2,
            contact_force_threshold_n: default_contact_force_threshold_n(),
            linear_damping: 0.05,
            angular_damping: 0.05,
            gravity_scale: 1.0,
            ccd_enabled: false,
            is_sensor: false,
            lock_rotations: false,
            lock_translations: false,
            layer: PhysicsLayer::Default,
        }
    }
}

impl RigidBodyDesc {
    /// Automatically derives mass, friction, and restitution from an `engine_core` Physical Material!
    pub fn from_material(mat: &Material, kind: BodyKind, shape: ColliderShapeDesc) -> Self {
        let volume_m3 = crate::materials::compute_shape_volume_m3(&shape);
        let profile_density =
            crate::materials::MaterialKind::from_surface_type(mat.physical.surface_type)
                .map(crate::materials::PhysicalMaterial::preset)
                .map(|profile| profile.density_kg_m3)
                .unwrap_or(1000.0);
        let density = if mat.physical.density_kg_m3.is_finite() && mat.physical.density_kg_m3 > 0.0
        {
            mat.physical.density_kg_m3
        } else {
            profile_density
        };
        let exact_mass = volume_m3 * density;
        let mass = if exact_mass.is_finite() && exact_mass > 0.0 {
            exact_mass.max(0.001)
        } else {
            1.0
        };
        Self {
            kind,
            shape,
            mass,
            friction: mat.effective_friction().clamp(0.05, 1.5),
            restitution: mat.physical.restitution.clamp(0.0, 0.98),
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RaycastHit {
    pub entity: Option<EntityId>,
    pub point: Vec3,
    pub normal: Vec3,
    pub distance: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterMoveResult {
    pub position: Vec3,
    pub grounded: bool,
    pub hit_wall: bool,
    pub hit_normal: Vec3,
    pub is_sliding_down_slope: bool,
    #[serde(default = "default_up_normal")]
    pub ground_normal: Vec3,
    #[serde(default)]
    pub slope_angle_deg: f32,
    #[serde(default)]
    pub support_entity: Option<EntityId>,
    #[serde(default)]
    pub stepped_up_m: f32,
    #[serde(default)]
    pub hit_ceiling: bool,
}

fn default_up_normal() -> Vec3 {
    Vec3::Y
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PhysicsMetrics {
    pub static_bodies: usize,
    pub dynamic_bodies: usize,
    pub kinematic_bodies: usize,
    pub total_colliders: usize,
    pub sensor_colliders: usize,
    pub trimesh_triangles: usize,
    pub queries_last_frame: usize,
    pub last_move_ms: f32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CollisionValidationReport {
    pub entities_checked: usize,
    pub colliders_active: usize,
    pub trimesh_triangles: usize,
    pub missing_colliders_repaired: usize,
    pub degenerate_tris_skipped: usize,
    pub invalid_transforms: usize,
}

#[derive(Debug, Clone, Copy)]
pub struct DebugColliderAabb {
    pub entity: Option<EntityId>,
    pub min: Vec3,
    pub max: Vec3,
    pub is_static: bool,
    pub is_sensor: bool,
}

struct KinematicControl {
    original_type: RigidBodyType,
    body_from_entity: Isometry<Real>,
    target_body: Isometry<Real>,
}

struct SuspendedBody {
    body_enabled: bool,
    colliders: Vec<(ColliderHandle, bool)>,
}

#[derive(Debug, Clone, Copy)]
struct ContactMaterial {
    kind: crate::materials::MaterialKind,
    static_friction: f32,
    dynamic_friction: f32,
    restitution: f32,
}

struct MaterialContactHooks<'a> {
    collider_materials: &'a HashMap<ColliderHandle, ContactMaterial>,
    interactions: &'a crate::materials::MaterialInteractionMatrix,
}

impl PhysicsHooks for MaterialContactHooks<'_> {
    fn modify_solver_contacts(&self, context: &mut ContactModificationContext<'_>) {
        let (Some(a), Some(b)) = (
            self.collider_materials.get(&context.collider1),
            self.collider_materials.get(&context.collider2),
        ) else {
            return;
        };

        let pair = self.interactions.resolve(a.kind, b.kind);
        let explicit_pair = self.interactions.has_override(a.kind, b.kind);
        // Rapier exposes one Coulomb coefficient per solver contact. Use the authored pair
        // coefficient when present; otherwise combine the live per-material coefficients.
        let static_friction = if explicit_pair {
            pair.static_friction
        } else {
            (a.static_friction * b.static_friction).sqrt()
        };
        let dynamic_friction = if explicit_pair {
            pair.dynamic_friction
        } else {
            (a.dynamic_friction * b.dynamic_friction).sqrt()
        };
        let restitution = if explicit_pair {
            pair.restitution
        } else {
            a.restitution.max(b.restitution) * 0.5 + (a.restitution * b.restitution).sqrt() * 0.5
        };
        for contact in context.solver_contacts.iter_mut() {
            let velocity_a = context
                .rigid_body1
                .and_then(|handle| context.bodies.get(handle))
                .map(|body| body.velocity_at_point(&contact.point))
                .unwrap_or_else(Vector::zeros);
            let velocity_b = context
                .rigid_body2
                .and_then(|handle| context.bodies.get(handle))
                .map(|body| body.velocity_at_point(&contact.point))
                .unwrap_or_else(Vector::zeros);
            let relative = velocity_a - velocity_b;
            let normal = *context.normal;
            let tangential_speed = (relative - normal * relative.dot(&normal)).norm();
            let friction = if tangential_speed <= 0.1 {
                static_friction
            } else {
                dynamic_friction
            };
            contact.friction = if friction.is_finite() {
                friction.clamp(0.0, 2.0)
            } else {
                0.6
            };
            contact.restitution = if restitution.is_finite() {
                restitution.clamp(0.0, 1.0)
            } else {
                0.0
            };
        }
    }
}

pub struct PhysicsWorld {
    pub gravity: Vec3,
    /// Project/world-authored interaction rules shared by contact analysis.
    pub material_interactions: crate::materials::MaterialInteractionMatrix,
    /// Global physics time scale (1.0 = normal, 0.25 = bullet-time slow-mo, 2.0 = fast-forward).
    pub time_scale: f32,
    /// Optional water buoyancy plane height (`Some(y)` enables realistic floating/drag below `y`).
    pub water_level: Option<f32>,
    integration_parameters: IntegrationParameters,
    pipeline: PhysicsPipeline,
    island_manager: IslandManager,
    broad_phase: DefaultBroadPhase,
    narrow_phase: NarrowPhase,
    rigid_body_set: RigidBodySet,
    collider_set: ColliderSet,
    impulse_joint_set: ImpulseJointSet,
    multibody_joint_set: MultibodyJointSet,
    ccd_solver: CCDSolver,
    query_pipeline: QueryPipeline,
    query_dirty: bool,
    entity_to_body: HashMap<EntityId, RigidBodyHandle>,
    collider_to_entity: HashMap<ColliderHandle, EntityId>,
    collider_materials: HashMap<ColliderHandle, ContactMaterial>,
    sensor_colliders: HashSet<ColliderHandle>,
    kinematic_controls: HashMap<EntityId, KinematicControl>,
    body_from_entity_offsets: HashMap<EntityId, Isometry<Real>>,
    suspended_bodies: HashMap<EntityId, SuspendedBody>,
    generated_static_meshes: HashMap<EntityId, StaticMeshSource>,
    cached_mat_revision: u64,
    cached_mat_collider_count: usize,
}

struct StaticMeshSource {
    mesh: std::sync::Weak<MeshData>,
    scale: Vec3,
    trimesh: bool,
}

impl Default for PhysicsWorld {
    fn default() -> Self {
        Self::new(Vec3::new(0.0, -9.81, 0.0))
    }
}

impl PhysicsWorld {
    pub fn new(gravity: Vec3) -> Self {
        Self {
            gravity,
            material_interactions: crate::materials::MaterialInteractionMatrix::default(),
            time_scale: 1.0,
            water_level: None,
            integration_parameters: IntegrationParameters::default(),
            pipeline: PhysicsPipeline::new(),
            island_manager: IslandManager::new(),
            broad_phase: DefaultBroadPhase::new(),
            narrow_phase: NarrowPhase::new(),
            rigid_body_set: RigidBodySet::new(),
            collider_set: ColliderSet::new(),
            impulse_joint_set: ImpulseJointSet::new(),
            multibody_joint_set: MultibodyJointSet::new(),
            ccd_solver: CCDSolver::new(),
            query_pipeline: QueryPipeline::new(),
            query_dirty: false,
            entity_to_body: HashMap::new(),
            collider_to_entity: HashMap::new(),
            collider_materials: HashMap::new(),
            sensor_colliders: HashSet::new(),
            kinematic_controls: HashMap::new(),
            body_from_entity_offsets: HashMap::new(),
            suspended_bodies: HashMap::new(),
            generated_static_meshes: HashMap::new(),
            cached_mat_revision: u64::MAX,
            cached_mat_collider_count: usize::MAX,
        }
    }

    pub fn body_count(&self) -> usize {
        self.rigid_body_set.len()
    }

    pub fn joint_count(&self) -> usize {
        self.impulse_joint_set.len()
    }

    pub fn has_body(&self, entity: EntityId) -> bool {
        self.entity_to_body.contains_key(&entity)
    }

    fn entity_isometry(position: Vec3, rotation: Quat) -> Option<Isometry<Real>> {
        if !position.is_finite() || !rotation.is_finite() || rotation.length_squared() < 1e-8 {
            return None;
        }
        let q = rotation.normalize();
        Some(Isometry::from_parts(
            Translation::new(position.x, position.y, position.z),
            rapier3d::na::UnitQuaternion::from_quaternion(rapier3d::na::Quaternion::new(
                q.w, q.x, q.y, q.z,
            )),
        ))
    }

    /// Records the actor pose corresponding to an already-created body. This
    /// preserves an off-center collider during physics-to-world synchronization.
    pub fn bind_body_to_entity_pose(
        &mut self,
        entity: EntityId,
        position: Vec3,
        rotation: Quat,
    ) -> bool {
        let Some(entity_pose) = Self::entity_isometry(position, rotation) else {
            return false;
        };
        let Some(body) = self
            .entity_to_body
            .get(&entity)
            .and_then(|handle| self.rigid_body_set.get(*handle))
        else {
            return false;
        };
        self.body_from_entity_offsets
            .insert(entity, entity_pose.inverse() * *body.position());
        true
    }

    /// Temporarily hand motion authority to a kinematic controller while
    /// preserving the body's local offset and original type.
    pub fn begin_kinematic_control(
        &mut self,
        entity: EntityId,
        position: Vec3,
        rotation: Quat,
    ) -> bool {
        if self.kinematic_controls.contains_key(&entity)
            || self.suspended_bodies.contains_key(&entity)
        {
            return false;
        }
        let Some(entity_pose) = Self::entity_isometry(position, rotation) else {
            return false;
        };
        let Some(&handle) = self.entity_to_body.get(&entity) else {
            return false;
        };
        let Some(body) = self.rigid_body_set.get_mut(handle) else {
            return false;
        };
        let body_pose = *body.position();
        let control = KinematicControl {
            original_type: body.body_type(),
            body_from_entity: entity_pose.inverse() * body_pose,
            target_body: body_pose,
        };
        body.set_body_type(RigidBodyType::KinematicPositionBased, true);
        body.set_next_kinematic_position(body_pose);
        self.body_from_entity_offsets
            .insert(entity, control.body_from_entity);
        self.kinematic_controls.insert(entity, control);
        true
    }

    /// Temporarily remove a carried entity's body from simulation and queries,
    /// retaining its body type, collider states and actor-relative offset.
    pub fn suspend_body(&mut self, entity: EntityId, position: Vec3, rotation: Quat) -> bool {
        if self.suspended_bodies.contains_key(&entity)
            || self.kinematic_controls.contains_key(&entity)
        {
            return false;
        }
        let Some(entity_pose) = Self::entity_isometry(position, rotation) else {
            return false;
        };
        let Some(&handle) = self.entity_to_body.get(&entity) else {
            return false;
        };
        let Some(body) = self.rigid_body_set.get_mut(handle) else {
            return false;
        };
        let body_enabled = body.is_enabled();
        let offset = entity_pose.inverse() * *body.position();
        let handles = body.colliders().to_vec();
        body.set_enabled(false);
        let mut colliders = Vec::with_capacity(handles.len());
        for handle in handles {
            if let Some(collider) = self.collider_set.get_mut(handle) {
                let enabled = collider.is_enabled();
                if body_enabled {
                    collider.set_enabled(false);
                }
                colliders.push((handle, enabled));
            }
        }
        self.body_from_entity_offsets.insert(entity, offset);
        self.suspended_bodies.insert(
            entity,
            SuspendedBody {
                body_enabled,
                colliders,
            },
        );
        self.query_dirty = true;
        true
    }

    /// Restore the original enabled states at a new entity pose after dropping.
    pub fn resume_body(&mut self, entity: EntityId, position: Vec3, rotation: Quat) -> bool {
        if Self::entity_isometry(position, rotation).is_none() {
            return false;
        }
        let Some(state) = self.suspended_bodies.remove(&entity) else {
            return false;
        };
        let Some(&handle) = self.entity_to_body.get(&entity) else {
            return false;
        };
        self.set_body_transform(entity, position, rotation);
        if let Some(body) = self.rigid_body_set.get_mut(handle) {
            body.set_enabled(state.body_enabled);
        }
        if state.body_enabled {
            for (handle, enabled) in state.colliders {
                if let Some(collider) = self.collider_set.get_mut(handle) {
                    collider.set_enabled(enabled);
                }
            }
        }
        self.query_dirty = true;
        true
    }

    /// Queue the controlled entity's target pose for the next physics step.
    pub fn set_kinematic_target(
        &mut self,
        entity: EntityId,
        position: Vec3,
        rotation: Quat,
    ) -> bool {
        let Some(entity_pose) = Self::entity_isometry(position, rotation) else {
            return false;
        };
        let Some(control) = self.kinematic_controls.get_mut(&entity) else {
            return false;
        };
        let Some(&handle) = self.entity_to_body.get(&entity) else {
            return false;
        };
        let Some(body) = self.rigid_body_set.get_mut(handle) else {
            return false;
        };
        control.target_body = entity_pose * control.body_from_entity;
        body.set_next_kinematic_position(control.target_body);
        true
    }

    /// Make the queued pose visible to immediate spatial queries (e.g. exit checks).
    pub fn flush_kinematic_target(&mut self, entity: EntityId) -> bool {
        let Some(control) = self.kinematic_controls.get(&entity) else {
            return false;
        };
        let Some(&handle) = self.entity_to_body.get(&entity) else {
            return false;
        };
        let Some(body) = self.rigid_body_set.get_mut(handle) else {
            return false;
        };
        body.set_position(control.target_body, true);
        body.set_next_kinematic_position(control.target_body);
        self.query_dirty = true;
        true
    }

    /// Release motion authority and restore the body's original type.
    pub fn end_kinematic_control(&mut self, entity: EntityId, release_velocity: Vec3) -> bool {
        let release_velocity = if release_velocity.is_finite() {
            release_velocity
        } else {
            Vec3::ZERO
        };
        let Some(control) = self.kinematic_controls.remove(&entity) else {
            return false;
        };
        let Some(&handle) = self.entity_to_body.get(&entity) else {
            return false;
        };
        let Some(body) = self.rigid_body_set.get_mut(handle) else {
            return false;
        };
        body.set_position(control.target_body, true);
        body.set_body_type(control.original_type, true);
        body.set_linvel(
            vector![release_velocity.x, release_velocity.y, release_velocity.z],
            true,
        );
        body.set_angvel(vector![0.0, 0.0, 0.0], true);
        self.query_dirty = true;
        true
    }

    /// Lazily synchronizes the spatial `QueryPipeline` BVH only when colliders were added/removed/stepped.
    pub fn refresh_queries(&mut self) {
        if self.query_dirty {
            // Rapier normally propagates teleports during a simulation step. Queries
            // must also see them when the editor has not advanced the simulation.
            self.rigid_body_set
                .propagate_modified_body_positions_to_colliders(&mut self.collider_set);
            self.query_pipeline.update(&self.collider_set);
            self.query_dirty = false;
        }
    }

    /// Removes a rigid body, its colliders, and any attached joints.
    pub fn remove_body(&mut self, entity: EntityId) -> bool {
        self.kinematic_controls.remove(&entity);
        self.body_from_entity_offsets.remove(&entity);
        self.suspended_bodies.remove(&entity);
        self.generated_static_meshes.remove(&entity);
        if let Some(handle) = self.entity_to_body.remove(&entity) {
            if let Some(body) = self.rigid_body_set.get(handle) {
                for collider in body.colliders() {
                    self.collider_to_entity.remove(collider);
                    self.sensor_colliders.remove(collider);
                    self.collider_materials.remove(collider);
                }
            }
            self.rigid_body_set.remove(
                handle,
                &mut self.island_manager,
                &mut self.collider_set,
                &mut self.impulse_joint_set,
                &mut self.multibody_joint_set,
                true,
            );
            self.query_dirty = true;
            return true;
        }
        false
    }

    /// Auto-generate a Rapier3D box collider matching any imported `MeshData`'s bounding box.
    pub fn add_mesh_aabb_collider(
        &mut self,
        entity: EntityId,
        position: Vec3,
        rotation: Quat,
        scale: Vec3,
        aabb: engine_core::mesh::Aabb,
        kind: BodyKind,
    ) {
        self.add_mesh_aabb_collider_impl(entity, position, rotation, scale, aabb, kind, None);
    }

    pub fn add_mesh_aabb_collider_with_material(
        &mut self,
        entity: EntityId,
        position: Vec3,
        rotation: Quat,
        scale: Vec3,
        aabb: engine_core::mesh::Aabb,
        kind: BodyKind,
        material: &Material,
    ) {
        self.add_mesh_aabb_collider_impl(
            entity,
            position,
            rotation,
            scale,
            aabb,
            kind,
            Some(material),
        );
    }

    fn add_mesh_aabb_collider_impl(
        &mut self,
        entity: EntityId,
        position: Vec3,
        rotation: Quat,
        scale: Vec3,
        aabb: engine_core::mesh::Aabb,
        kind: BodyKind,
        material: Option<&Material>,
    ) {
        let Some(entity_pose) = Self::entity_isometry(position, rotation) else {
            return;
        };
        if !scale.is_finite()
            || !aabb.min.is_finite()
            || !aabb.max.is_finite()
            || aabb.min.x > aabb.max.x
            || aabb.min.y > aabb.max.y
            || aabb.min.z > aabb.max.z
        {
            return;
        }
        let ext = (aabb.extents() * scale.abs()).max(Vec3::splat(0.15));
        let shape = ColliderShapeDesc::Box {
            half_extents: ext.to_array(),
        };
        let desc = material.map_or_else(
            || RigidBodyDesc {
                kind,
                shape: shape.clone(),
                ..Default::default()
            },
            |surface| RigidBodyDesc::from_material(surface, kind, shape.clone()),
        );
        self.add_body(
            entity,
            position + rotation.normalize() * (aabb.center() * scale),
            rotation.normalize(),
            &desc,
        );
        if let Some(body) = self
            .entity_to_body
            .get(&entity)
            .and_then(|h| self.rigid_body_set.get(*h))
        {
            self.body_from_entity_offsets
                .insert(entity, entity_pose.inverse() * *body.position());
        }
    }

    /// Builds an exact triangle-mesh (`TriMesh`) static collider directly from any `MeshData` (e.g. Terrain or Level Geometry).
    #[allow(clippy::too_many_arguments)]
    pub fn add_trimesh_collider(
        &mut self,
        entity: EntityId,
        position: Vec3,
        rotation: Quat,
        scale: Vec3,
        mesh: &MeshData,
        friction: f32,
        restitution: f32,
    ) -> bool {
        if mesh.indices.len() < 3 || mesh.vertices.is_empty() {
            return false;
        }
        self.remove_body(entity);
        let mut verts: Vec<Point<Real>> = Vec::with_capacity(mesh.vertices.len());
        for v in &mesh.vertices {
            let p = [
                v.position[0] * scale.x,
                v.position[1] * scale.y,
                v.position[2] * scale.z,
            ];
            if p[0].is_finite() && p[1].is_finite() && p[2].is_finite() {
                verts.push(point![p[0], p[1], p[2]]);
            } else {
                verts.push(point![0.0, 0.0, 0.0]);
            }
        }
        let n_v = verts.len() as u32;
        let mut tris: Vec<[u32; 3]> = Vec::with_capacity(mesh.indices.len() / 3);
        for c in mesh.indices.as_chunks::<3>().0 {
            if c[0] >= n_v
                || c[1] >= n_v
                || c[2] >= n_v
                || c[0] == c[1]
                || c[1] == c[2]
                || c[2] == c[0]
            {
                continue;
            }
            let a = verts[c[0] as usize];
            let b = verts[c[1] as usize];
            let d = verts[c[2] as usize];
            let area2 = (b - a).cross(&(d - a)).norm_squared();
            if area2 > 1e-10 {
                tris.push([c[0], c[1], c[2]]);
            }
        }
        if tris.is_empty() {
            return false;
        }

        let rot = rapier3d::na::UnitQuaternion::from_quaternion(rapier3d::na::Quaternion::new(
            rotation.w, rotation.x, rotation.y, rotation.z,
        ));
        let body = RigidBodyBuilder::fixed()
            .translation(vector![position.x, position.y, position.z])
            .rotation(rot.scaled_axis())
            .build();
        let body_handle = self.rigid_body_set.insert(body);
        let col = ColliderBuilder::trimesh(verts, tris)
            .friction(friction)
            .restitution(restitution)
            .active_events(ActiveEvents::COLLISION_EVENTS | ActiveEvents::CONTACT_FORCE_EVENTS)
            .contact_force_event_threshold(default_contact_force_threshold_n())
            .build();
        let col_handle =
            self.collider_set
                .insert_with_parent(col, body_handle, &mut self.rigid_body_set);
        self.entity_to_body.insert(entity, body_handle);
        self.collider_to_entity.insert(col_handle, entity);
        self.query_dirty = true;
        true
    }

    pub fn add_body(
        &mut self,
        entity: EntityId,
        position: Vec3,
        rotation: Quat,
        desc: &RigidBodyDesc,
    ) {
        self.remove_body(entity);
        let safe_pos = if position.is_finite() {
            position
        } else {
            Vec3::ZERO
        };
        let safe_rot = if rotation.is_finite() && rotation.length_squared() > 1e-6 {
            rotation.normalize()
        } else {
            Quat::IDENTITY
        };
        let mut builder = match desc.kind {
            BodyKind::Static => RigidBodyBuilder::fixed(),
            BodyKind::Dynamic => RigidBodyBuilder::dynamic(),
            BodyKind::Kinematic => RigidBodyBuilder::kinematic_position_based(),
        };
        let rot = rapier3d::na::UnitQuaternion::from_quaternion(rapier3d::na::Quaternion::new(
            safe_rot.w, safe_rot.x, safe_rot.y, safe_rot.z,
        ));
        builder = builder
            .translation(vector![safe_pos.x, safe_pos.y, safe_pos.z])
            .rotation(rot.scaled_axis())
            .linear_damping(desc.linear_damping.clamp(0.0, 20.0))
            .angular_damping(desc.angular_damping.clamp(0.0, 20.0))
            .gravity_scale(if desc.gravity_scale.is_finite() {
                desc.gravity_scale
            } else {
                1.0
            })
            .ccd_enabled(desc.ccd_enabled);

        if desc.lock_rotations {
            builder = builder.lock_rotations();
        }
        if desc.lock_translations {
            builder = builder.lock_translations();
        }

        let body_handle = self.rigid_body_set.insert(builder.build());

        let mut col_builder = match desc.shape {
            ColliderShapeDesc::Box { half_extents: h } => ColliderBuilder::cuboid(
                h[0].abs().max(0.005),
                h[1].abs().max(0.005),
                h[2].abs().max(0.005),
            ),
            ColliderShapeDesc::Sphere { radius } => ColliderBuilder::ball(radius.abs().max(0.005)),
            ColliderShapeDesc::CapsuleY {
                half_height,
                radius,
            } => ColliderBuilder::capsule_y(half_height.abs().max(0.005), radius.abs().max(0.005)),
            ColliderShapeDesc::CylinderY {
                half_height,
                radius,
            } => ColliderBuilder::cylinder(half_height.abs().max(0.005), radius.abs().max(0.005)),
            ColliderShapeDesc::ConeY {
                half_height,
                radius,
            } => ColliderBuilder::cone(half_height.abs().max(0.005), radius.abs().max(0.005)),
        };
        let groups =
            InteractionGroups::new(Group::from_bits_truncate(desc.layer as u32), Group::ALL);
        col_builder = col_builder
            .friction(desc.friction)
            .restitution(desc.restitution)
            .mass(desc.mass.max(0.001))
            .sensor(desc.is_sensor)
            .collision_groups(groups)
            .active_hooks(ActiveHooks::MODIFY_SOLVER_CONTACTS)
            .active_events(ActiveEvents::COLLISION_EVENTS | ActiveEvents::CONTACT_FORCE_EVENTS)
            .contact_force_event_threshold(if desc.contact_force_threshold_n.is_finite() {
                desc.contact_force_threshold_n.max(0.0)
            } else {
                default_contact_force_threshold_n()
            });

        let col_handle = self.collider_set.insert_with_parent(
            col_builder.build(),
            body_handle,
            &mut self.rigid_body_set,
        );

        if desc.is_sensor {
            self.sensor_colliders.insert(col_handle);
        }
        self.entity_to_body.insert(entity, body_handle);
        self.collider_to_entity.insert(col_handle, entity);
        self.query_dirty = true;
    }

    /// Connects two physics entities with a physical Joint / Constraint (Fixed, Hinge, Spherical, Prismatic, Spring).
    pub fn add_joint(
        &mut self,
        entity_a: EntityId,
        entity_b: EntityId,
        kind: JointKind,
        anchor_a: Vec3,
        anchor_b: Vec3,
    ) -> bool {
        let (Some(&ha), Some(&hb)) = (
            self.entity_to_body.get(&entity_a),
            self.entity_to_body.get(&entity_b),
        ) else {
            return false;
        };
        let pa = point![anchor_a.x, anchor_a.y, anchor_a.z];
        let pb = point![anchor_b.x, anchor_b.y, anchor_b.z];
        let joint: GenericJoint = match kind {
            JointKind::Fixed => FixedJointBuilder::new()
                .local_anchor1(pa)
                .local_anchor2(pb)
                .build()
                .into(),
            JointKind::Revolute { axis } => {
                let ax = UnitVector::new_normalize(vector![axis[0], axis[1], axis[2]]);
                RevoluteJointBuilder::new(ax)
                    .local_anchor1(pa)
                    .local_anchor2(pb)
                    .build()
                    .into()
            }
            JointKind::Spherical => SphericalJointBuilder::new()
                .local_anchor1(pa)
                .local_anchor2(pb)
                .build()
                .into(),
            JointKind::Prismatic { axis } => {
                let ax = UnitVector::new_normalize(vector![axis[0], axis[1], axis[2]]);
                PrismaticJointBuilder::new(ax)
                    .local_anchor1(pa)
                    .local_anchor2(pb)
                    .build()
                    .into()
            }
            JointKind::Spring {
                rest_length,
                stiffness,
                damping,
            } => SpringJointBuilder::new(rest_length, stiffness, damping)
                .local_anchor1(pa)
                .local_anchor2(pb)
                .build()
                .into(),
        };
        self.impulse_joint_set.insert(ha, hb, joint, true);
        true
    }

    pub fn apply_force(&mut self, entity: EntityId, force: Vec3) {
        if let Some(&h) = self.entity_to_body.get(&entity) {
            if let Some(body) = self.rigid_body_set.get_mut(h) {
                body.add_force(vector![force.x, force.y, force.z], true);
            }
        }
    }

    pub fn apply_impulse(&mut self, entity: EntityId, impulse: Vec3) {
        if let Some(&h) = self.entity_to_body.get(&entity) {
            if let Some(body) = self.rigid_body_set.get_mut(h) {
                body.apply_impulse(vector![impulse.x, impulse.y, impulse.z], true);
            }
        }
    }

    /// Returns SI mass and linear velocity for an active dynamic body only.
    pub fn dynamic_body_mass_and_velocity(&self, entity: EntityId) -> Option<(f32, Vec3)> {
        let handle = *self.entity_to_body.get(&entity)?;
        let body = self.rigid_body_set.get(handle)?;
        if !body.is_dynamic() || !body.is_enabled() {
            return None;
        }
        let velocity = body.linvel();
        Some((
            body.mass().max(0.001),
            Vec3::new(velocity.x, velocity.y, velocity.z),
        ))
    }

    pub fn apply_torque_impulse(&mut self, entity: EntityId, torque: Vec3) {
        if let Some(&h) = self.entity_to_body.get(&entity) {
            if let Some(body) = self.rigid_body_set.get_mut(h) {
                body.apply_torque_impulse(vector![torque.x, torque.y, torque.z], true);
            }
        }
    }

    /// Updates friction and restitution for every collider attached to an entity.
    pub fn set_surface_response(
        &mut self,
        entity: EntityId,
        friction: f32,
        restitution: f32,
    ) -> bool {
        let Some(&body_handle) = self.entity_to_body.get(&entity) else {
            return false;
        };
        let Some(body) = self.rigid_body_set.get(body_handle) else {
            return false;
        };
        let collider_handles = body.colliders().to_vec();
        let friction = if friction.is_finite() {
            friction.clamp(0.0, 10.0)
        } else {
            0.6
        };
        let restitution = if restitution.is_finite() {
            restitution.clamp(0.0, 1.0)
        } else {
            0.2
        };
        let mut updated = false;
        for handle in collider_handles {
            if let Some(collider) = self.collider_set.get_mut(handle) {
                collider.set_friction(friction);
                collider.set_restitution(restitution);
                updated = true;
            }
        }
        updated
    }

    /// Blasts all dynamic rigid bodies within `radius` outward and upward with linear distance falloff.
    /// Returns the number of affected bodies.
    pub fn apply_radial_explosion(
        &mut self,
        origin: Vec3,
        radius: f32,
        strength: f32,
        upward_lift: f32,
        ctx: &EngineContext,
    ) -> usize {
        let mut affected = 0;
        let r = radius.max(0.1);
        for (_, body) in self.rigid_body_set.iter_mut() {
            if !body.is_dynamic() {
                continue;
            }
            let pos = body.translation();
            let bpos = Vec3::new(pos.x, pos.y, pos.z);
            let delta = bpos - origin;
            let dist = delta.length();
            if dist <= r {
                let falloff = (1.0 - (dist / r)).clamp(0.15, 1.0);
                let dir = if dist > 0.001 { delta / dist } else { Vec3::Y };
                let imp = (dir + Vec3::Y * upward_lift).normalize_or_zero() * (strength * falloff);
                body.apply_impulse(vector![imp.x, imp.y, imp.z], true);
                body.apply_torque_impulse(vector![imp.z * 0.15, imp.y * 0.1, -imp.x * 0.15], true);
                affected += 1;
            }
        }
        ctx.hooks.do_action(
            "physics.explosion",
            "engine_physics",
            &json!({
                "origin": [origin.x, origin.y, origin.z],
                "radius": radius,
                "strength": strength,
                "affected_bodies": affected
            }),
        );
        affected
    }

    /// Returns all entities whose physics body position lies within `radius` of `center`.
    pub fn overlap_sphere(&self, center: Vec3, radius: f32) -> Vec<EntityId> {
        let r2 = radius * radius;
        let mut hits = Vec::new();
        for (&eid, &h) in &self.entity_to_body {
            if let Some(body) = self.rigid_body_set.get(h) {
                let t = body.translation();
                let p = Vec3::new(t.x, t.y, t.z);
                if p.distance_squared(center) <= r2 {
                    hits.push(eid);
                }
            }
        }
        hits
    }

    pub fn set_velocity(&mut self, entity: EntityId, velocity: Vec3) {
        if let Some(&h) = self.entity_to_body.get(&entity) {
            if let Some(body) = self.rigid_body_set.get_mut(h) {
                body.set_linvel(vector![velocity.x, velocity.y, velocity.z], true);
            }
        }
    }

    /// Teleport a physics body to match an Editor Gizmo transform drag (zeroes velocity).
    pub fn set_body_transform(&mut self, entity: EntityId, position: Vec3, rotation: Quat) {
        let Some(mut pose) = Self::entity_isometry(position, rotation) else {
            return;
        };
        if let Some(offset) = self.body_from_entity_offsets.get(&entity) {
            pose *= *offset;
        }
        if let Some(&h) = self.entity_to_body.get(&entity) {
            if let Some(body) = self.rigid_body_set.get_mut(h) {
                body.set_position(pose, true);
                if let Some(control) = self.kinematic_controls.get_mut(&entity) {
                    control.target_body = pose;
                    body.set_next_kinematic_position(pose);
                }
                body.set_linvel(vector![0.0, 0.0, 0.0], true);
                body.set_angvel(vector![0.0, 0.0, 0.0], true);
                self.query_dirty = true;
            }
        }
    }

    pub fn set_ccd_enabled(&mut self, entity: EntityId, enabled: bool) {
        if let Some(&h) = self.entity_to_body.get(&entity) {
            if let Some(body) = self.rigid_body_set.get_mut(h) {
                body.enable_ccd(enabled);
            }
        }
    }

    pub fn velocity(&self, entity: EntityId) -> Option<Vec3> {
        let &h = self.entity_to_body.get(&entity)?;
        let body = self.rigid_body_set.get(h)?;
        let v = body.linvel();
        Some(Vec3::new(v.x, v.y, v.z))
    }

    pub fn raycast(&mut self, origin: Vec3, dir: Vec3, max_dist: f32) -> Option<RaycastHit> {
        if !origin.is_finite() || !dir.is_finite() || !max_dist.is_finite() || max_dist <= 0.0 {
            return None;
        }
        let dir = dir.normalize_or_zero();
        if dir.length_squared() < 1e-6 {
            return None;
        }
        self.refresh_queries();
        let ray = Ray::new(
            point![origin.x, origin.y, origin.z],
            vector![dir.x, dir.y, dir.z],
        );
        let (handle, intersection) = self.query_pipeline.cast_ray_and_get_normal(
            &self.rigid_body_set,
            &self.collider_set,
            &ray,
            max_dist,
            true,
            QueryFilter::default(),
        )?;
        let pt = ray.point_at(intersection.time_of_impact);
        let n = intersection.normal;
        Some(RaycastHit {
            entity: self.collider_to_entity.get(&handle).copied(),
            point: Vec3::new(pt.x, pt.y, pt.z),
            normal: Vec3::new(n.x, n.y, n.z),
            distance: intersection.time_of_impact,
        })
    }

    /// Universal Rapier3D Kinematic Character Controller with Sweep-and-Slide, Autostep (sidewalks/stairs),
    /// Slope Limit, Substepped Anti-Tunneling for dashes/sprints, and Depenetration!
    #[allow(clippy::too_many_arguments)]
    pub fn move_character_capsule(
        &mut self,
        current_foot_pos: Vec3,
        desired_translation: Vec3,
        radius: f32,
        height: f32,
        step_height: f32,
        max_slope_deg: f32,
        dt: f32,
        ignore_entity: Option<EntityId>,
    ) -> CharacterMoveResult {
        // Default stateless path assumes grounded only when vertical translation is tiny (walking flat/downslope).
        let likely_grounded = desired_translation.y <= 0.0 && desired_translation.y >= -0.06;
        self.move_character_capsule_stateful(
            current_foot_pos,
            desired_translation,
            radius,
            height,
            step_height,
            max_slope_deg,
            likely_grounded,
            dt,
            ignore_entity,
        )
    }

    /// Stateful Rapier3D Character Capsule sweep that strictly gates `snap_to_ground` and `autostep`
    /// on `was_grounded && desired_translation.y <= 0.001` so airborne falling/apex frames NEVER
    /// snap prematurely by 24cm onto floors or ledges, while also reporting exact ground normal,
    /// slope angle, ceiling head-bump, stair step-up height, and dynamic/moving support entity.
    #[allow(clippy::too_many_arguments)]
    pub fn move_character_capsule_stateful(
        &mut self,
        current_foot_pos: Vec3,
        desired_translation: Vec3,
        radius: f32,
        height: f32,
        step_height: f32,
        max_slope_deg: f32,
        was_grounded: bool,
        dt: f32,
        ignore_entity: Option<EntityId>,
    ) -> CharacterMoveResult {
        self.refresh_queries();
        let r = radius.max(0.08);
        let h = height.max(r * 2.1);
        let half_h = ((h - 2.0 * r) * 0.5).max(0.05);
        let center_y_off = r + half_h;
        let shape = Capsule::new_y(half_h, r);

        const CONTROLLER_OFFSET_M: f32 = 0.02;
        let keep_ground_glue = was_grounded && desired_translation.y <= 0.001;
        let controller = KinematicCharacterController {
            up: Vector::y_axis(),
            offset: CharacterLength::Absolute(CONTROLLER_OFFSET_M),
            slide: true,
            autostep: if keep_ground_glue && step_height > 0.01 {
                Some(CharacterAutostep {
                    max_height: CharacterLength::Absolute(step_height),
                    min_width: CharacterLength::Absolute(r * 0.60),
                    include_dynamic_bodies: false,
                })
            } else {
                None
            },
            max_slope_climb_angle: max_slope_deg.to_radians(),
            min_slope_slide_angle: (max_slope_deg + 4.0).to_radians(),
            snap_to_ground: if keep_ground_glue {
                Some(CharacterLength::Absolute(0.20))
            } else {
                None
            },
            normal_nudge_factor: 1e-4,
        };

        let ignore_body = ignore_entity.and_then(|eid| self.entity_to_body.get(&eid).copied());
        let mut filter = QueryFilter::default().exclude_sensors();
        if let Some(bh) = ignore_body {
            filter = filter.exclude_rigid_body(bh);
        }

        let disp_len = desired_translation.length();
        // Continuous CCD sweep step <= 45% of capsule radius prevents tunneling into thin walls/buildings
        // even during high-speed dodges or low-FPS frames (30 FPS).
        let max_substep_m = (r * 0.45).max(0.10);
        let substeps = ((disp_len / max_substep_m).ceil() as usize).clamp(1, 12);
        let sub_disp = desired_translation / substeps as f32;
        let sub_dt = (dt / substeps as f32).max(1.0 / 240.0);

        let mut pos = current_foot_pos + Vec3::Y * center_y_off;
        let mut grounded = false;
        let mut hit_wall = false;
        let mut hit_ceiling = false;
        let mut hit_normal = Vec3::ZERO;
        let mut ground_normal = Vec3::Y;
        let mut support_entity = None;
        let mut sliding_slope = false;

        for _ in 0..substeps {
            let iso = Isometry::translation(pos.x, pos.y, pos.z);
            let mut collisions = Vec::new();
            let eff = controller.move_shape(
                sub_dt,
                &self.rigid_body_set,
                &self.collider_set,
                &self.query_pipeline,
                &shape,
                &iso,
                vector![sub_disp.x, sub_disp.y, sub_disp.z],
                filter,
                |c| collisions.push(c),
            );
            pos += Vec3::new(eff.translation.x, eff.translation.y, eff.translation.z);
            grounded = grounded || eff.grounded;
            sliding_slope = sliding_slope || eff.is_sliding_down_slope;
            for c in collisions {
                let n = Vec3::new(c.hit.normal1.x, c.hit.normal1.y, c.hit.normal1.z)
                    .normalize_or_zero();
                if n.y > 0.45 {
                    ground_normal = n;
                    if let Some(eid) = self.collider_to_entity.get(&c.handle).copied() {
                        support_entity = Some(eid);
                    }
                } else if n.y < -0.55 {
                    hit_ceiling = true;
                } else if n.length_squared() > 0.25 {
                    hit_wall = true;
                    hit_normal = n;
                }
            }
        }

        let mut resolved_foot = pos - Vec3::Y * center_y_off;
        // Stop idle vertical creep: when stationary on the ground (`desired_translation.y <= 0`),
        // Rapier's `normal_nudge_factor` (1e-4) nudges the resting capsule upward by +0.1 mm/frame
        // above its `CONTROLLER_OFFSET_M` equilibrium. Clamp back to `rest_y` and suppress micro XZ drift.
        if was_grounded
            && grounded
            && desired_translation.x.abs() < 1e-5
            && desired_translation.z.abs() < 1e-5
            && desired_translation.y <= 0.0
            && resolved_foot.y > current_foot_pos.y
            && (resolved_foot.y - current_foot_pos.y) < 0.002
        {
            if let Some(probe) =
                self.probe_ground_surface(current_foot_pos, r * 0.65, 0.28, ignore_entity)
            {
                if probe.normal.y >= 0.45 && current_foot_pos.y >= probe.point.y {
                    resolved_foot.y = current_foot_pos.y;
                    let dx = resolved_foot.x - current_foot_pos.x;
                    let dz = resolved_foot.z - current_foot_pos.z;
                    if dx.hypot(dz) < 0.002 {
                        resolved_foot.x = current_foot_pos.x;
                        resolved_foot.z = current_foot_pos.z;
                    }
                    ground_normal = probe.normal;
                    support_entity = probe.entity;
                }
            }
        }
        // Downward support probe when grounded to capture exact floor normal & moving platform entity
        if grounded && support_entity.is_none() {
            if let Some(probe) =
                self.probe_ground_surface(resolved_foot, r * 0.65, 0.28, ignore_entity)
            {
                ground_normal = probe.normal;
                support_entity = probe.entity;
            }
        }
        let slope_angle_deg = ground_normal
            .dot(Vec3::Y)
            .clamp(-1.0, 1.0)
            .acos()
            .to_degrees();
        let stepped_up_m = if keep_ground_glue {
            (resolved_foot.y - (current_foot_pos.y + desired_translation.y)).max(0.0)
        } else {
            0.0
        };

        CharacterMoveResult {
            position: resolved_foot,
            grounded,
            hit_wall,
            hit_normal,
            is_sliding_down_slope: sliding_slope,
            ground_normal,
            slope_angle_deg,
            support_entity,
            stepped_up_m,
            hit_ceiling,
        }
    }

    /// Sphere-cast downward probe from inside the character capsule down to `max_drop_m` below `foot_pos`.
    /// Works accurately across uneven LiDAR TriMeshes (including `y < 0`), stairs, ramps, and moving platforms.
    pub fn probe_ground_surface(
        &mut self,
        foot_pos: Vec3,
        probe_radius: f32,
        max_drop_m: f32,
        ignore_entity: Option<EntityId>,
    ) -> Option<RaycastHit> {
        self.refresh_queries();
        let r = probe_radius.clamp(0.04, 0.45);
        let start_y = foot_pos.y + r + 0.35;
        let max_toi = (0.35 + max_drop_m.max(0.05)).max(0.1);
        let ball = Ball::new(r);
        let start_iso = Isometry::translation(foot_pos.x, start_y, foot_pos.z);
        let dir = vector![0.0, -1.0, 0.0];
        let ignore_body = ignore_entity.and_then(|eid| self.entity_to_body.get(&eid).copied());
        let mut filter = QueryFilter::default().exclude_sensors();
        if let Some(bh) = ignore_body {
            filter = filter.exclude_rigid_body(bh);
        }
        if let Some((handle, hit)) = self.query_pipeline.cast_shape(
            &self.rigid_body_set,
            &self.collider_set,
            &start_iso,
            &dir,
            &ball,
            rapier3d::parry::query::ShapeCastOptions {
                max_time_of_impact: max_toi,
                target_distance: 0.0,
                stop_at_penetration: false,
                compute_impact_geometry_on_penetration: true,
            },
            filter,
        ) {
            let n = Vec3::new(hit.normal1.x, hit.normal1.y, hit.normal1.z).normalize_or_zero();
            let normal = if n.length_squared() > 0.25 {
                n
            } else {
                Vec3::Y
            };
            let contact_y = start_y - hit.time_of_impact - r;
            return Some(RaycastHit {
                entity: self.collider_to_entity.get(&handle).copied(),
                point: Vec3::new(foot_pos.x, contact_y, foot_pos.z),
                normal,
                distance: (foot_pos.y - contact_y).abs(),
            });
        }
        None
    }

    /// Checks whether a character standing at `foot_pos` can expand its capsule up to `target_height`
    /// without intersecting overhead ceilings/geometry (used for uncrouch & traversal clearance).
    pub fn has_ceiling_clearance(
        &mut self,
        foot_pos: Vec3,
        radius: f32,
        target_height: f32,
        ignore_entity: Option<EntityId>,
    ) -> bool {
        self.refresh_queries();
        let r = (radius * 0.90).max(0.06);
        let h = target_height.max(r * 2.2);
        let half_h = ((h - 2.0 * r) * 0.5).max(0.05);
        let center = foot_pos + Vec3::Y * (r + half_h + 0.03);
        let shape = Capsule::new_y(half_h, r);
        let iso = Isometry::translation(center.x, center.y, center.z);
        let ignore_body = ignore_entity.and_then(|eid| self.entity_to_body.get(&eid).copied());
        let mut filter = QueryFilter::default().exclude_sensors();
        if let Some(bh) = ignore_body {
            filter = filter.exclude_rigid_body(bh);
        }
        self.query_pipeline
            .intersection_with_shape(
                &self.rigid_body_set,
                &self.collider_set,
                &iso,
                &shape,
                filter,
            )
            .is_none()
    }

    /// Rapier3D Sphere-Cast Camera Collision Avoidance: pulls a 3rd-person camera cleanly
    /// in front of walls/buildings so it never clips inside city geometry!
    pub fn resolve_camera_spring_arm(
        &mut self,
        pivot: Vec3,
        desired_cam_pos: Vec3,
        probe_radius: f32,
        ignore_entity: Option<EntityId>,
    ) -> Vec3 {
        self.refresh_queries();
        let dir_vec = desired_cam_pos - pivot;
        let max_dist = dir_vec.length();
        if max_dist < 0.05 {
            return desired_cam_pos;
        }
        let dir = dir_vec / max_dist;
        let shape = Ball::new(probe_radius.clamp(0.08, 0.45));
        let iso = Isometry::translation(pivot.x, pivot.y, pivot.z);
        let mut filter = QueryFilter::default().exclude_sensors();
        if let Some(bh) = ignore_entity.and_then(|eid| self.entity_to_body.get(&eid).copied()) {
            filter = filter.exclude_rigid_body(bh);
        }
        let opts = rapier3d::parry::query::ShapeCastOptions {
            max_time_of_impact: max_dist,
            target_distance: 0.02,
            stop_at_penetration: true,
            compute_impact_geometry_on_penetration: false,
        };
        if let Some((_, hit)) = self.query_pipeline.cast_shape(
            &self.rigid_body_set,
            &self.collider_set,
            &iso,
            &vector![dir.x, dir.y, dir.z],
            &shape,
            opts,
            filter,
        ) {
            let safe_d = (hit.time_of_impact - 0.12).max(0.55);
            return pivot + dir * safe_d;
        }
        desired_cam_pos
    }

    /// Synchronizes & validates ALL static world entities (including giant batched urban building TriMeshes,
    /// terrain, roads, balconies, vehicles & props) into Rapier3D `PhysicsWorld`!
    pub fn sync_world_static_colliders(
        &mut self,
        world: &engine_core::world::World,
        meshes: &engine_core::asset_registry::AssetRegistry,
    ) -> CollisionValidationReport {
        self.sync_world_static_colliders_impl(world, meshes, None)
    }

    pub fn sync_world_static_colliders_with_materials(
        &mut self,
        world: &engine_core::world::World,
        meshes: &engine_core::asset_registry::AssetRegistry,
        materials: &engine_core::material::MaterialLibrary,
    ) -> CollisionValidationReport {
        self.sync_world_static_colliders_impl(world, meshes, Some(materials))
    }

    fn sync_world_static_colliders_impl(
        &mut self,
        world: &engine_core::world::World,
        meshes: &engine_core::asset_registry::AssetRegistry,
        materials: Option<&engine_core::material::MaterialLibrary>,
    ) -> CollisionValidationReport {
        let mut rep = CollisionValidationReport::default();
        let active_entities: HashSet<EntityId> = world
            .entities
            .values()
            .filter(|entity| entity.active)
            .map(|entity| entity.id)
            .collect();
        let stale_bodies: Vec<EntityId> = self
            .entity_to_body
            .keys()
            .filter(|entity_id| !active_entities.contains(entity_id))
            .copied()
            .collect();
        for entity_id in stale_bodies {
            self.remove_body(entity_id);
        }
        for ent in world.entities.values() {
            if !ent.active {
                continue;
            }
            let mut ancestor_excluded = false;
            let mut cur_parent = ent.parent;
            let mut hops = 0usize;
            while let Some(pid) = cur_parent {
                if hops > 32 {
                    break;
                }
                if let Some(pe) = world.entities.get(&pid) {
                    if !pe.active
                        || pe.tags.contains("CharacterRoot")
                        || pe.tags.contains("CharacterVisual")
                        || pe.tags.contains("NoCollision")
                        || pe.tags.contains("Dead")
                    {
                        ancestor_excluded = true;
                        break;
                    }
                    cur_parent = pe.parent;
                } else {
                    break;
                }
                hops += 1;
            }
            if ent.light.is_some()
                || ancestor_excluded
                || ent.class_name == "PlayerStart"
                || ent.class_name == "NiagaraActor"
                || ent.class_name == "SkeletalCharacterPart"
                || ent.tags.contains("PlayerStart")
                || ent.tags.contains("NiagaraVFX")
                || ent.tags.contains("CharacterRoot")
                || ent.tags.contains("CharacterVisual")
                || ent.tags.contains("SkeletalCharacterPart")
                || ent.tags.contains("M50DynamicActor")
                || ent.tags.contains("Weapon")
                || ent.tags.contains("Dead")
                || ent.tags.contains("NoCollision")
                || ent.tags.contains("Light")
                || ent.tags.contains("SkyDome")
                || ent.name.contains("Sky")
            {
                if self.generated_static_meshes.contains_key(&ent.id) {
                    self.remove_body(ent.id);
                }
                continue;
            }
            rep.entities_checked += 1;
            let Some((mname, mesh_arc)) = ent
                .mesh
                .as_deref()
                .and_then(|name| meshes.peek_mesh_by_name(name).map(|mesh| (name, mesh)))
            else {
                if self.generated_static_meshes.contains_key(&ent.id) {
                    self.remove_body(ent.id);
                }
                continue;
            };
            let mesh: &MeshData = &mesh_arc;
            let surface = ent
                .material
                .as_deref()
                .and_then(|name| materials.and_then(|library| library.get(name)));

            let world_tf = world.world_matrix(ent.id);
            let (world_scale, world_rot, world_pos) = if ent.parent.is_some() {
                world_tf.to_scale_rotation_translation()
            } else {
                (
                    ent.transform.scale,
                    ent.transform.rotation,
                    ent.transform.position,
                )
            };
            if !world_pos.is_finite() || !world_scale.is_finite() {
                rep.invalid_transforms += 1;
                continue;
            }

            let requested_dynamic = ent.tags.contains("PhysicsDynamic");
            let trimesh = !requested_dynamic
                && (mname.starts_with("urban_")
                    || mname.contains("Terrain")
                    || mname.contains("Sponza")
                    || mesh.indices.len() >= 180);
            let source = std::sync::Arc::downgrade(&mesh_arc);
            let changed = self
                .generated_static_meshes
                .get(&ent.id)
                .is_some_and(|prior| {
                    !std::sync::Weak::ptr_eq(&prior.mesh, &source)
                        || prior.scale != world_scale
                        || prior.trimesh != trimesh
                });
            let body_needs_rebuild = !self.has_body(ent.id)
                || (requested_dynamic && self.dynamic_body_mass_and_velocity(ent.id).is_none())
                || changed;
            if body_needs_rebuild {
                if self.has_body(ent.id) {
                    self.remove_body(ent.id);
                }
                let ok = if trimesh {
                    self.add_trimesh_collider(
                        ent.id,
                        world_pos,
                        world_rot,
                        world_scale,
                        mesh,
                        surface.map_or(0.75, |m| m.effective_friction()),
                        surface.map_or(0.05, |m| m.physical.restitution),
                    )
                } else {
                    let body_kind = if requested_dynamic {
                        BodyKind::Dynamic
                    } else {
                        BodyKind::Static
                    };
                    if let Some(material) = surface {
                        self.add_mesh_aabb_collider_with_material(
                            ent.id,
                            world_pos,
                            world_rot,
                            world_scale,
                            mesh.aabb(),
                            body_kind,
                            material,
                        );
                    } else {
                        self.add_mesh_aabb_collider(
                            ent.id,
                            world_pos,
                            world_rot,
                            world_scale,
                            mesh.aabb(),
                            body_kind,
                        );
                    }
                    true
                };
                if ok {
                    if !requested_dynamic {
                        self.generated_static_meshes.insert(
                            ent.id,
                            StaticMeshSource {
                                mesh: source,
                                scale: world_scale,
                                trimesh,
                            },
                        );
                    }
                    rep.missing_colliders_repaired += 1;
                }
            }
        }
        self.refresh_queries();
        let metrics = self.metrics();
        rep.colliders_active = metrics.total_colliders;
        rep.trimesh_triangles = metrics.trimesh_triangles;
        rep
    }

    pub fn metrics(&self) -> PhysicsMetrics {
        let mut m = PhysicsMetrics::default();
        for (_, b) in self.rigid_body_set.iter() {
            if b.is_fixed() {
                m.static_bodies += 1;
            } else if b.is_dynamic() {
                m.dynamic_bodies += 1;
            } else {
                m.kinematic_bodies += 1;
            }
        }
        m.total_colliders = self.collider_set.len();
        m.sensor_colliders = self.sensor_colliders.len();
        for (_, c) in self.collider_set.iter() {
            if let Some(tm) = c.shape().as_trimesh() {
                m.trimesh_triangles += tm.num_triangles();
            }
        }
        m
    }

    /// Collects nearby collider AABBs for the live `F4` Collision Debugger overlay.
    pub fn debug_colliders_near(
        &self,
        center: Vec3,
        radius_m: f32,
        max_count: usize,
    ) -> Vec<DebugColliderAabb> {
        let mut out = Vec::new();
        for (ch, col) in self.collider_set.iter() {
            let aabb = col.compute_aabb();
            let min = Vec3::new(aabb.mins.x, aabb.mins.y, aabb.mins.z);
            let max = Vec3::new(aabb.maxs.x, aabb.maxs.y, aabb.maxs.z);
            let c = (min + max) * 0.5;
            if c.distance(center) <= radius_m
                || (center.x >= min.x
                    && center.x <= max.x
                    && center.z >= min.z
                    && center.z <= max.z)
            {
                let is_static = col
                    .parent()
                    .and_then(|bh| self.rigid_body_set.get(bh))
                    .map_or(true, |b| b.is_fixed());
                out.push(DebugColliderAabb {
                    entity: self.collider_to_entity.get(&ch).copied(),
                    min,
                    max,
                    is_static,
                    is_sensor: col.is_sensor(),
                });
                if out.len() >= max_count {
                    break;
                }
            }
        }
        out
    }

    /// Substepped physics step for high mass ratios & stacked stability (§34).
    pub fn step_substepped(
        &mut self,
        ctx: &EngineContext,
        dt: f32,
        substeps: usize,
        velocity_iters: usize,
    ) {
        let n = substeps.clamp(1, 8);
        self.integration_parameters.num_solver_iterations =
            std::num::NonZeroUsize::new(velocity_iters.clamp(4, 32)).unwrap();
        let sub_dt = dt / n as f32;
        for _ in 0..n {
            self.step(ctx, sub_dt);
        }
    }

    /// Step physics (with Time Scale & optional Water Buoyancy), sync transforms to `World`,
    /// and emit `physics.impact`, `physics.trigger_enter`, and `physics.trigger_exit` hooks.
    pub fn step(&mut self, ctx: &EngineContext, dt: f32) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let _guard = ctx.profiler.scope("physics.step", "Physics");
        let ts = if self.time_scale.is_finite() {
            self.time_scale.clamp(0.05, 4.0)
        } else {
            1.0
        };
        // Never enlarge a short frame: doing so makes simulation run faster than
        // wall time at high FPS or under slow motion.
        let scaled_dt = (dt * ts).min(1.0 / 20.0);
        if scaled_dt <= 0.0 {
            return;
        }
        self.integration_parameters.dt = scaled_dt;

        // Refresh surface tags only when colliders, material slots, or MaterialLibrary revision changed!
        let mat_dirty = !ctx
            .changes
            .write()
            .drain_subsystem(engine_core::command::DirtyFlags::MATERIAL_SLOTS)
            .is_empty();
        let current_mat_rev = ctx.materials.read().revision();
        if mat_dirty
            || self.cached_mat_revision != current_mat_rev
            || self.cached_mat_collider_count != self.collider_to_entity.len()
        {
            self.collider_materials.clear();
            let world = ctx.world.read();
            let materials = ctx.materials.read();
            for (&collider, &entity_id) in &self.collider_to_entity {
                let Some(material_name) = world
                    .get(entity_id)
                    .and_then(|entity| entity.material.as_deref())
                else {
                    continue;
                };
                let Some(material) = materials.get(material_name) else {
                    continue;
                };
                let Some(kind) = crate::materials::MaterialKind::from_core_material(material)
                else {
                    continue;
                };
                self.collider_materials.insert(
                    collider,
                    ContactMaterial {
                        kind,
                        static_friction: if material.physical.friction.is_finite() {
                            material.effective_friction().clamp(0.0, 2.0)
                        } else {
                            0.8
                        },
                        dynamic_friction: if material.physical.friction.is_finite() {
                            material.effective_friction().clamp(0.0, 2.0)
                        } else {
                            0.6
                        },
                        restitution: if material.physical.restitution.is_finite() {
                            material.physical.restitution.clamp(0.0, 1.0)
                        } else {
                            0.0
                        },
                    },
                );
            }
            self.cached_mat_revision = current_mat_rev;
            self.cached_mat_collider_count = self.collider_to_entity.len();
        }

        // Apply realistic Water Buoyancy & Fluid Drag if water_level is enabled
        if let Some(water_y) = self.water_level {
            for (_, body) in self.rigid_body_set.iter_mut() {
                if !body.is_dynamic() {
                    continue;
                }
                let y = body.translation().y;
                if y < water_y {
                    let depth = (water_y - y).clamp(0.0, 3.0);
                    let mass = body.mass().max(1.0);
                    let buoyancy_force = mass * (-self.gravity.y.min(-1.0)) * (1.0 + depth * 1.15);
                    let lv = *body.linvel();
                    let drag = vector![-lv.x * mass * 2.2, -lv.y * mass * 3.0, -lv.z * mass * 2.2];
                    body.add_force(vector![drag.x, buoyancy_force + drag.y, drag.z], true);
                }
            }
        }

        let g = vector![self.gravity.x, self.gravity.y, self.gravity.z];
        let (collision_send, collision_recv) = rapier3d::crossbeam::channel::unbounded();
        let (contact_force_send, contact_force_recv) = rapier3d::crossbeam::channel::unbounded();
        let event_handler = ChannelEventCollector::new(collision_send, contact_force_send);
        let contact_hooks = MaterialContactHooks {
            collider_materials: &self.collider_materials,
            interactions: &self.material_interactions,
        };

        self.pipeline.step(
            &g,
            &self.integration_parameters,
            &mut self.island_manager,
            &mut self.broad_phase,
            &mut self.narrow_phase,
            &mut self.rigid_body_set,
            &mut self.collider_set,
            &mut self.impulse_joint_set,
            &mut self.multibody_joint_set,
            &mut self.ccd_solver,
            Some(&mut self.query_pipeline),
            &contact_hooks,
            &event_handler,
        );

        let mut contact_forces = HashMap::new();
        while let Ok(event) = contact_force_recv.try_recv() {
            contact_forces.insert((event.collider1, event.collider2), event);
        }
        for event in contact_forces.values() {
            if event.total_force_magnitude <= 0.0 {
                continue;
            }
            let entity_a = self
                .collider_to_entity
                .get(&event.collider1)
                .map(|id| id.to_string());
            let entity_b = self
                .collider_to_entity
                .get(&event.collider2)
                .map(|id| id.to_string());
            ctx.hooks.do_action(
                "physics.contact_force",
                "engine_physics",
                &json!({
                    "entity_a": entity_a,
                    "entity_b": entity_b,
                    "total_force_n": [event.total_force.x, event.total_force.y, event.total_force.z],
                    "total_force_magnitude_n": event.total_force_magnitude,
                    "max_force_direction": [event.max_force_direction.x, event.max_force_direction.y, event.max_force_direction.z],
                    "max_force_magnitude_n": event.max_force_magnitude,
                    "impulse_estimate_n_s": event.total_force_magnitude * scaled_dt,
                }),
            );
        }

        // Sync transforms back to World
        {
            let mut world = ctx.world.write();
            for (&entity_id, &body_handle) in &self.entity_to_body {
                if let (Some(entity), Some(body)) = (
                    world.get_mut(entity_id),
                    self.rigid_body_set.get(body_handle),
                ) {
                    if !body.is_enabled() {
                        continue;
                    }
                    let pose = if let Some(offset) = self.body_from_entity_offsets.get(&entity_id) {
                        body.position() * offset.inverse()
                    } else {
                        *body.position()
                    };
                    let t = pose.translation.vector;
                    let r = pose.rotation;
                    entity.transform.position = Vec3::new(t.x, t.y, t.z);
                    entity.transform.rotation = Quat::from_xyzw(r.i, r.j, r.k, r.w);
                }
            }
        }

        // Dispatch collision & sensor trigger hooks
        while let Ok(evt) = collision_recv.try_recv() {
            match evt {
                CollisionEvent::Started(c1, c2, flags) => {
                    let id1 = self.collider_to_entity.get(&c1).copied();
                    let id2 = self.collider_to_entity.get(&c2).copied();
                    let e1 = id1.map(|u| u.to_string());
                    let e2 = id2.map(|u| u.to_string());
                    let is_sensor = flags.contains(CollisionEventFlags::SENSOR)
                        || self.sensor_colliders.contains(&c1)
                        || self.sensor_colliders.contains(&c2);
                    let hook = if is_sensor {
                        "physics.trigger_enter"
                    } else {
                        core_hooks::PHYSICS_IMPACT
                    };
                    let body_motion = |collider_handle| {
                        self.collider_set
                            .get(collider_handle)
                            .and_then(|collider| collider.parent())
                            .and_then(|body_handle| self.rigid_body_set.get(body_handle))
                            .map(|body| {
                                let velocity = *body.linvel();
                                let mass = if body.is_dynamic() {
                                    body.mass().max(0.0)
                                } else {
                                    0.0
                                };
                                (velocity, mass)
                            })
                            .unwrap_or((vector![0.0, 0.0, 0.0], 0.0))
                    };
                    let (velocity_a, mass_a_kg) = body_motion(c1);
                    let (velocity_b, mass_b_kg) = body_motion(c2);
                    let relative_speed_m_s = (velocity_a - velocity_b).norm();
                    let contact = self.narrow_phase.contact_pair(c1, c2).and_then(|pair| {
                        let collider_a = self.collider_set.get(c1)?;
                        let collider_b = self.collider_set.get(c2)?;
                        let (manifold, point) = pair.find_deepest_contact()?;
                        let point_a = collider_a.position().transform_point(&point.local_p1);
                        let point_b = collider_b.position().transform_point(&point.local_p2);
                        let point = (point_a.coords + point_b.coords) * 0.5;
                        let normal = manifold.data.normal;
                        let resolved_impulse = contact_forces
                            .get(&(c1, c2))
                            .or_else(|| contact_forces.get(&(c2, c1)))
                            .map(|event| event.total_force_magnitude * scaled_dt)
                            .unwrap_or_else(|| pair.total_impulse_magnitude());
                        let normal = Vec3::new(normal.x, normal.y, normal.z).normalize_or_zero();
                        let relative_velocity = Vec3::new(
                            velocity_a.x - velocity_b.x,
                            velocity_a.y - velocity_b.y,
                            velocity_a.z - velocity_b.z,
                        );
                        let inverse_mass_sum = if mass_a_kg > 0.0 {
                            1.0 / mass_a_kg
                        } else {
                            0.0
                        } + if mass_b_kg > 0.0 {
                            1.0 / mass_b_kg
                        } else {
                            0.0
                        };
                        let effective_mass = if inverse_mass_sum > 0.0 {
                            1.0 / inverse_mass_sum
                        } else {
                            0.0
                        };
                        let impulse_estimate = effective_mass * relative_velocity.dot(normal).abs();
                        Some((
                            [point.x, point.y, point.z],
                            [normal.x, normal.y, normal.z],
                            impulse_estimate,
                            resolved_impulse,
                        ))
                    });
                    let entity_material = |entity_id: Option<EntityId>| {
                        let material_name = entity_id.and_then(|id| {
                            ctx.world
                                .read()
                                .get(id)
                                .and_then(|entity| entity.material.clone())
                        });
                        let materials = ctx.materials.read();
                        material_name
                            .as_deref()
                            .and_then(|name| materials.get(name))
                            .or_else(|| materials.get("default"))
                            .cloned()
                            .or_else(|| {
                                Some(Material::preset(
                                    "default",
                                    engine_core::material::PhysicalSurfaceType::Custom,
                                ))
                            })
                    };
                    let material_a = entity_material(id1);
                    let material_b = entity_material(id2);
                    let surface_a = material_a
                        .as_ref()
                        .map(|material| format!("{:?}", material.physical.surface_type));
                    let surface_b = material_b
                        .as_ref()
                        .map(|material| format!("{:?}", material.physical.surface_type));
                    let (contact_point, contact_normal, impulse_estimate_n_s, resolved_impulse_n_s) =
                        contact
                            .map(|(point, normal, estimate, resolved)| {
                                (Some(point), Some(normal), estimate, resolved)
                            })
                            .unwrap_or((None, None, 0.0, 0.0));
                    ctx.hooks.do_action(
                        hook,
                        "engine_physics",
                        &json!({
                            "entity_a": e1,
                            "entity_b": e2,
                            "velocity_a_m_s": [velocity_a.x, velocity_a.y, velocity_a.z],
                            "velocity_b_m_s": [velocity_b.x, velocity_b.y, velocity_b.z],
                            "mass_a_kg": mass_a_kg,
                            "mass_b_kg": mass_b_kg,
                            "relative_speed_m_s": relative_speed_m_s,
                            "contact_point_m": contact_point,
                            "contact_normal": contact_normal,
                            "normal_impulse_estimate_n_s": impulse_estimate_n_s,
                            "resolved_impulse_n_s": resolved_impulse_n_s,
                            "surface_a": surface_a,
                            "surface_b": surface_b,
                            "is_sensor": is_sensor,
                        }),
                    );
                    if !is_sensor {
                        if let (Some(point), Some(normal), Some(material_a), Some(material_b)) = (
                            contact_point,
                            contact_normal,
                            material_a.as_ref(),
                            material_b.as_ref(),
                        ) {
                            let surface_a = material_a.physical.surface_type;
                            let surface_b = material_b.physical.surface_type;
                            let existing_damage_a =
                                id1.and_then(|id| {
                                    let world = ctx.world.read();
                                    world
                                        .get(id)
                                        .and_then(|entity| entity.components.get("ImpactDamage"))
                                        .and_then(|damage| damage.as_f64())
                                })
                                .unwrap_or(0.0) as f32;
                            let existing_damage_b =
                                id2.and_then(|id| {
                                    let world = ctx.world.read();
                                    world
                                        .get(id)
                                        .and_then(|entity| entity.components.get("ImpactDamage"))
                                        .and_then(|damage| damage.as_f64())
                                })
                                .unwrap_or(0.0) as f32;
                            let report =
                                crate::impact::analyze_impact_with_core_materials_and_matrix(
                                    &crate::impact::ImpactInput {
                                        entity_a: id1,
                                        entity_b: id2,
                                        mass_a_kg,
                                        mass_b_kg,
                                        vel_a: Vec3::new(velocity_a.x, velocity_a.y, velocity_a.z),
                                        vel_b: Vec3::new(velocity_b.x, velocity_b.y, velocity_b.z),
                                        contact_point: Vec3::from_array(point),
                                        contact_normal: Vec3::from_array(normal),
                                        material_a:
                                            crate::materials::MaterialKind::from_surface_type(
                                                surface_a,
                                            )
                                            .unwrap_or(crate::materials::MaterialKind::Plastic),
                                        material_b:
                                            crate::materials::MaterialKind::from_surface_type(
                                                surface_b,
                                            )
                                            .unwrap_or(crate::materials::MaterialKind::Plastic),
                                        existing_damage_a,
                                        existing_damage_b,
                                    },
                                    material_a,
                                    material_b,
                                    &self.material_interactions,
                                );
                            {
                                let mut world = ctx.world.write();
                                for (entity_id, delta, outcome) in [
                                    (report.entity_a, report.damage_delta_a, report.outcome_a),
                                    (report.entity_b, report.damage_delta_b, report.outcome_b),
                                ] {
                                    let Some(entity_id) = entity_id else {
                                        continue;
                                    };
                                    let Some(entity) = world.get_mut(entity_id) else {
                                        continue;
                                    };
                                    if delta > 0.0 {
                                        let current = entity
                                            .components
                                            .get("ImpactDamage")
                                            .and_then(|value| value.as_f64())
                                            .unwrap_or(0.0)
                                            as f32;
                                        entity.components.insert(
                                            "ImpactDamage".into(),
                                            json!((current + delta).clamp(0.0, 1.0)),
                                        );
                                    }
                                    entity.components.insert(
                                        "LastImpactOutcome".into(),
                                        json!(format!("{:?}", outcome)),
                                    );
                                }
                            }
                            let should_fracture = report.outcome_a
                                == crate::impact::ImpactOutcome::FractureShatter
                                || report.outcome_b
                                    == crate::impact::ImpactOutcome::FractureShatter;

                            // Publish typed ImpactReport + unified cross-subsystem impact contract (zero JSON overhead!)
                            ctx.events.publish_typed(report.clone());
                            let _ = engine_core::impact_pipeline::dispatch_physical_impact(
                                ctx,
                                &engine_core::impact_pipeline::PhysicalImpactContract {
                                    primary_entity: report.entity_a.or(report.entity_b),
                                    secondary_entity: report.entity_b,
                                    world_point: Vec3::from_array(point),
                                    world_normal: Vec3::from_array(normal),
                                    relative_speed_mps: relative_speed_m_s,
                                    absorbed_energy_j: report.absorbed_energy_j,
                                    impulse_ns: resolved_impulse_n_s.max(impulse_estimate_n_s),
                                    primary_surface: surface_a,
                                    secondary_surface: surface_b,
                                    computed_damage: (report.damage_delta_a
                                        + report.damage_delta_b)
                                        * 100.0,
                                    should_fracture,
                                    source_tag: "engine_physics".into(),
                                },
                            );

                            if ctx.hooks.has_action_listeners("physics.impact_report")
                                || (should_fracture
                                    && ctx.hooks.has_action_listeners("physics.fracture"))
                            {
                                let payload =
                                    serde_json::to_value(&report).unwrap_or_else(|_| json!({}));
                                ctx.hooks.do_action(
                                    "physics.impact_report",
                                    "engine_physics",
                                    &payload,
                                );
                                if should_fracture {
                                    ctx.hooks.do_action(
                                        "physics.fracture",
                                        "engine_physics",
                                        &payload,
                                    );
                                }
                            }
                        }
                    }
                }
                CollisionEvent::Stopped(c1, c2, flags) => {
                    let is_sensor = flags.contains(CollisionEventFlags::SENSOR)
                        || self.sensor_colliders.contains(&c1)
                        || self.sensor_colliders.contains(&c2);
                    if is_sensor {
                        let e1 = self.collider_to_entity.get(&c1).map(|u| u.to_string());
                        let e2 = self.collider_to_entity.get(&c2).map(|u| u.to_string());
                        ctx.hooks.do_action(
                            "physics.trigger_exit",
                            "engine_physics",
                            &json!({ "entity_a": e1, "entity_b": e2 }),
                        );
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn material_driven_body_mass_uses_si_density_and_exact_shape_volume() {
        use super::*;
        use engine_core::material::{Material, PhysicalSurfaceType};

        let material = Material::preset("copper", PhysicalSurfaceType::Copper);
        let desc = RigidBodyDesc::from_material(
            &material,
            BodyKind::Dynamic,
            ColliderShapeDesc::Box {
                half_extents: [0.5, 0.5, 0.5],
            },
        );
        assert!((desc.mass - 8960.0).abs() < 0.1);
    }

    #[test]
    fn authored_pair_friction_changes_rapier_solver_motion() {
        use super::*;
        use crate::materials::{ImpactEffectProfile, MaterialInteraction, MaterialKind};
        use engine_core::material::{Material, PhysicalSurfaceType};
        use engine_core::world::Entity;

        let slide_speed = |pair_friction: f32| {
            let ctx = EngineContext::new();
            let steel = Material::preset("test_steel", PhysicalSurfaceType::Metal);
            let stone = Material::preset("test_stone", PhysicalSurfaceType::Rock);
            ctx.materials.write().insert(steel.clone());
            ctx.materials.write().insert(stone.clone());

            let floor = ctx.world.write().spawn(
                Entity::new("SteelFloor")
                    .with_mesh("cube", "test_steel")
                    .with_transform(engine_core::world::Transform::from_xyz(0.0, -0.5, 0.0)),
            );
            let body = ctx.world.write().spawn(
                Entity::new("StoneBlock")
                    .with_mesh("cube", "test_stone")
                    .with_transform(engine_core::world::Transform::from_xyz(0.0, 0.49, 0.0)),
            );

            let mut physics = PhysicsWorld::default();
            let shape = ColliderShapeDesc::Box {
                half_extents: [0.5, 0.5, 0.5],
            };
            physics.add_body(
                floor,
                Vec3::new(0.0, -0.5, 0.0),
                Quat::IDENTITY,
                &RigidBodyDesc::from_material(&steel, BodyKind::Static, shape.clone()),
            );
            physics.add_body(
                body,
                Vec3::new(0.0, 0.49, 0.0),
                Quat::IDENTITY,
                &RigidBodyDesc::from_material(&stone, BodyKind::Dynamic, shape),
            );
            physics.set_velocity(body, Vec3::new(4.0, 0.0, 0.0));
            physics.material_interactions.set_override(
                MaterialKind::Steel,
                MaterialKind::Stone,
                MaterialInteraction {
                    static_friction: pair_friction,
                    dynamic_friction: pair_friction,
                    restitution: 0.0,
                    rolling_resistance: 0.0,
                    impact_absorption: 0.0,
                    effect: ImpactEffectProfile::StoneDust,
                },
            );
            for _ in 0..120 {
                physics.step(&ctx, 1.0 / 60.0);
            }
            physics.velocity(body).unwrap().x.abs()
        };

        let low_friction_speed = slide_speed(0.02);
        let high_friction_speed = slide_speed(1.8);
        assert!(
            low_friction_speed > high_friction_speed + 0.5,
            "pair friction did not reach Rapier solver: low={low_friction_speed:.3}, high={high_friction_speed:.3}"
        );
    }

    #[test]
    fn world_mesh_colliders_inherit_assigned_physical_material_response() {
        use super::*;
        use engine_core::material::{Material, PhysicalSurfaceType};
        use engine_core::mesh::{MeshData, Vertex};
        use engine_core::world::Entity;

        let ctx = EngineContext::new();
        let entity = ctx.world.write().spawn(Entity::new("IcePlatform"));
        ctx.world.write().get_mut(entity).unwrap().material = Some("test_ice".into());
        ctx.insert_mesh(
            "ice_platform_mesh",
            MeshData::new(
                "ice_platform_mesh",
                vec![
                    Vertex {
                        position: [-2.0, 0.0, -2.0],
                        normal: [0.0, 1.0, 0.0],
                        uv: [0.0, 0.0],
                        color: [1.0; 4],
                    },
                    Vertex {
                        position: [2.0, 0.0, -2.0],
                        normal: [0.0, 1.0, 0.0],
                        uv: [1.0, 0.0],
                        color: [1.0; 4],
                    },
                    Vertex {
                        position: [2.0, 0.0, 2.0],
                        normal: [0.0, 1.0, 0.0],
                        uv: [1.0, 1.0],
                        color: [1.0; 4],
                    },
                    Vertex {
                        position: [-2.0, 0.0, 2.0],
                        normal: [0.0, 1.0, 0.0],
                        uv: [0.0, 1.0],
                        color: [1.0; 4],
                    },
                ],
                vec![0, 1, 2, 0, 2, 3],
            ),
        );
        ctx.world.write().get_mut(entity).unwrap().mesh = Some("ice_platform_mesh".into());
        let mut material = Material::preset("test_ice", PhysicalSurfaceType::Rock);
        material.physical.friction = 0.11;
        material.physical.restitution = 0.83;
        ctx.materials.write().insert(material);

        let mut physics = PhysicsWorld::default();
        physics.sync_world_static_colliders_with_materials(
            &ctx.world.read(),
            &ctx.asset_registry.read(),
            &ctx.materials.read(),
        );
        let body = &physics.rigid_body_set[physics.entity_to_body[&entity]];
        let collider = &physics.collider_set[body.colliders()[0]];
        assert!((collider.friction() - 0.11).abs() < 1e-5);
        assert!((collider.restitution() - 0.83).abs() < 1e-5);
        assert!(physics.set_surface_response(entity, 0.42, 0.27));
        let body = &physics.rigid_body_set[physics.entity_to_body[&entity]];
        let collider = &physics.collider_set[body.colliders()[0]];
        assert!((collider.friction() - 0.42).abs() < 1e-5);
        assert!((collider.restitution() - 0.27).abs() < 1e-5);
    }

    #[test]
    fn static_surface_material_friction_changes_dynamic_body_motion() {
        use super::*;
        use engine_core::material::{Material, PhysicalSurfaceType};
        use engine_core::mesh::Aabb;
        use engine_core::world::Entity;

        fn travel_distance(surface_friction: f32) -> f32 {
            let ctx = EngineContext::new();
            let mut physics = PhysicsWorld::default();
            let floor = ctx.world.write().spawn(Entity::new("FrictionFloor"));
            let box_id = ctx.world.write().spawn(Entity::new("SlidingBox"));
            let mut floor_material = Material::preset("test_surface", PhysicalSurfaceType::Rock);
            floor_material.physical.friction = surface_friction;
            physics.add_mesh_aabb_collider_with_material(
                floor,
                Vec3::new(0.0, -0.2, 0.0),
                Quat::IDENTITY,
                Vec3::ONE,
                Aabb {
                    min: Vec3::new(-8.0, -0.2, -8.0),
                    max: Vec3::new(8.0, 0.2, 8.0),
                },
                BodyKind::Static,
                &floor_material,
            );
            physics.add_body(
                box_id,
                Vec3::new(0.0, 0.2, 0.0),
                Quat::IDENTITY,
                &RigidBodyDesc {
                    mass: 1.0,
                    friction: 0.6,
                    linear_damping: 0.0,
                    angular_damping: 0.0,
                    lock_rotations: true,
                    shape: ColliderShapeDesc::Box {
                        half_extents: [0.2; 3],
                    },
                    ..Default::default()
                },
            );
            physics.set_velocity(box_id, Vec3::X * 5.0);
            for _ in 0..120 {
                physics.step(&ctx, 1.0 / 60.0);
            }
            let distance = ctx.world.read().get(box_id).unwrap().transform.position.x;
            distance
        }

        let low_grip_distance = travel_distance(0.1);
        let high_grip_distance = travel_distance(0.9);
        assert!(
            low_grip_distance > high_grip_distance + 0.5,
            "surface friction did not materially change sliding: low={low_grip_distance}, high={high_grip_distance}",
        );
    }

    #[test]
    fn carried_body_is_absent_from_queries_and_restores_at_drop_pose() {
        use super::*;
        use engine_core::world::Entity;
        let ctx = EngineContext::new();
        let entity = ctx.world.write().spawn(Entity::new("Pickup"));
        let mut physics = PhysicsWorld::default();
        physics.add_body(
            entity,
            Vec3::new(0.0, 0.5, 0.0),
            Quat::IDENTITY,
            &RigidBodyDesc {
                kind: BodyKind::Dynamic,
                shape: ColliderShapeDesc::Box {
                    half_extents: [0.2, 0.2, 0.2],
                },
                ..Default::default()
            },
        );
        assert!(physics
            .raycast(Vec3::new(0.0, 3.0, 0.0), Vec3::NEG_Y, 5.0)
            .is_some());
        assert!(physics.suspend_body(entity, Vec3::ZERO, Quat::IDENTITY));
        assert!(!physics.suspend_body(entity, Vec3::ZERO, Quat::IDENTITY));
        assert!(physics
            .raycast(Vec3::new(0.0, 3.0, 0.0), Vec3::NEG_Y, 5.0)
            .is_none());

        ctx.world
            .write()
            .get_mut(entity)
            .unwrap()
            .transform
            .position = Vec3::new(2.0, 1.0, 0.0);
        physics.step(&ctx, 1.0 / 60.0);
        assert_eq!(
            ctx.world.read().get(entity).unwrap().transform.position,
            Vec3::new(2.0, 1.0, 0.0)
        );
        assert!(physics.resume_body(entity, Vec3::new(4.0, 0.0, 0.0), Quat::IDENTITY));
        assert!(physics
            .raycast(Vec3::new(0.0, 3.0, 0.0), Vec3::NEG_Y, 5.0)
            .is_none());
        assert_eq!(
            physics
                .raycast(Vec3::new(4.0, 3.0, 0.0), Vec3::NEG_Y, 5.0)
                .unwrap()
                .entity,
            Some(entity)
        );
        assert_eq!(
            physics.rigid_body_set[physics.entity_to_body[&entity]].body_type(),
            RigidBodyType::Dynamic
        );
        physics.step(&ctx, 1.0 / 60.0);
        let pos = ctx.world.read().get(entity).unwrap().transform.position;
        assert!((pos.x - 4.0).abs() < 0.01 && pos.y.abs() < 0.01);
    }

    #[test]
    fn suspended_body_preserves_intentionally_disabled_colliders() {
        use super::*;
        use engine_core::world::Entity;
        let ctx = EngineContext::new();
        let entity = ctx.world.write().spawn(Entity::new("DisabledCollider"));
        let mut physics = PhysicsWorld::default();
        physics.add_body(
            entity,
            Vec3::ZERO,
            Quat::IDENTITY,
            &RigidBodyDesc::default(),
        );
        let body_handle = physics.entity_to_body[&entity];
        let collider_handle = physics.rigid_body_set[body_handle].colliders()[0];
        physics
            .collider_set
            .get_mut(collider_handle)
            .unwrap()
            .set_enabled(false);
        assert!(physics.suspend_body(entity, Vec3::ZERO, Quat::IDENTITY));
        assert!(physics.resume_body(entity, Vec3::X, Quat::IDENTITY));
        assert!(physics.rigid_body_set[body_handle].is_enabled());
        assert!(!physics.collider_set[collider_handle].is_enabled());
        physics.step(&ctx, 1.0 / 60.0);
        assert!(!physics.collider_set[collider_handle].is_enabled());
    }
    #[test]
    fn mesh_aabb_center_follows_entity_rotation() {
        use super::*;
        use engine_core::{mesh::Aabb, world::Entity};
        let ctx = EngineContext::new();
        let entity = ctx.world.write().spawn(Entity::new("OffsetMesh"));
        let mut physics = PhysicsWorld::default();
        physics.add_mesh_aabb_collider(
            entity,
            Vec3::ZERO,
            Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
            Vec3::ONE,
            Aabb {
                min: Vec3::new(1.5, -0.5, -0.5),
                max: Vec3::new(2.5, 0.5, 0.5),
            },
            BodyKind::Static,
        );
        assert_eq!(
            physics
                .raycast(Vec3::new(0.0, 3.0, -2.0), Vec3::NEG_Y, 5.0)
                .unwrap()
                .entity,
            Some(entity)
        );
        assert!(physics
            .raycast(Vec3::new(2.0, 3.0, 0.0), Vec3::NEG_Y, 5.0)
            .is_none());
        physics.step(&ctx, 1.0 / 60.0);
        assert!(
            ctx.world
                .read()
                .get(entity)
                .unwrap()
                .transform
                .position
                .length()
                < 1e-4
        );
        physics.set_body_transform(
            entity,
            Vec3::new(5.0, 0.0, 0.0),
            Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
        );
        assert_eq!(
            physics
                .raycast(Vec3::new(5.0, 3.0, -2.0), Vec3::NEG_Y, 5.0)
                .unwrap()
                .entity,
            Some(entity)
        );
        let invalid = ctx.world.write().spawn(Entity::new("InvalidMesh"));
        physics.add_mesh_aabb_collider(
            invalid,
            Vec3::ZERO,
            Quat::IDENTITY,
            Vec3::ONE,
            Aabb::empty(),
            BodyKind::Static,
        );
        assert!(!physics.has_body(invalid));
    }
    #[test]
    fn kinematic_control_moves_collider_and_preserves_entity_offset_and_body_type() {
        use super::*;
        use engine_core::world::Entity;

        for kind in [BodyKind::Static, BodyKind::Dynamic] {
            let ctx = EngineContext::new();
            let mut physics = PhysicsWorld::default();
            let entity = ctx.world.write().spawn(Entity::new("ControlledBody"));
            physics.add_body(
                entity,
                Vec3::new(0.35, 0.75, 0.0),
                Quat::IDENTITY,
                &RigidBodyDesc {
                    kind,
                    shape: ColliderShapeDesc::Box {
                        half_extents: [0.5, 0.5, 0.5],
                    },
                    ..Default::default()
                },
            );
            assert!(physics.bind_body_to_entity_pose(entity, Vec3::ZERO, Quat::IDENTITY));
            physics.step(&ctx, 1.0 / 60.0);
            let before_control = ctx.world.read().get(entity).unwrap().transform.position;
            assert!(
                before_control.x.abs() < 1e-4 && before_control.y.abs() < 0.01,
                "{kind:?}: {before_control:?}"
            );
            assert!(physics.begin_kinematic_control(entity, before_control, Quat::IDENTITY));
            assert!(!physics.begin_kinematic_control(entity, Vec3::ZERO, Quat::IDENTITY));
            let rotated = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
            assert!(physics.set_kinematic_target(entity, Vec3::new(3.0, 0.0, 0.0), rotated));
            physics.step(&ctx, 1.0 / 60.0);
            let pos = ctx.world.read().get(entity).unwrap().transform.position;
            assert!(
                (pos - Vec3::new(3.0, 0.0, 0.0)).length() < 1e-3,
                "{kind:?}: {pos:?}"
            );
            assert!(physics
                .raycast(Vec3::new(3.0, 4.0, -0.35), Vec3::NEG_Y, 5.0)
                .is_some());
            assert!(physics
                .raycast(Vec3::new(0.0, 4.0, 0.0), Vec3::NEG_Y, 5.0)
                .is_none());

            assert!(physics.set_kinematic_target(entity, Vec3::new(5.0, 0.0, 0.0), rotated));
            assert!(physics.flush_kinematic_target(entity));
            assert!(physics
                .raycast(Vec3::new(5.0, 4.0, -0.35), Vec3::NEG_Y, 5.0)
                .is_some());
            assert!(physics.end_kinematic_control(entity, Vec3::ZERO));
            let body = physics
                .rigid_body_set
                .get(physics.entity_to_body[&entity])
                .unwrap();
            assert_eq!(
                body.body_type(),
                if kind == BodyKind::Static {
                    RigidBodyType::Fixed
                } else {
                    RigidBodyType::Dynamic
                }
            );
            physics.step(&ctx, 1.0 / 60.0);
            let released = ctx.world.read().get(entity).unwrap().transform.position;
            assert!(
                (released.x - 5.0).abs() < 0.01 && released.y.abs() < 0.01,
                "{kind:?}: {released:?}"
            );
            physics.set_body_transform(entity, Vec3::new(8.0, 0.0, 0.0), rotated);
            assert!(physics
                .raycast(Vec3::new(8.0, 4.0, -0.35), Vec3::NEG_Y, 5.0)
                .is_some());
            assert!(physics.remove_body(entity));
            assert!(!physics.body_from_entity_offsets.contains_key(&entity));
        }
    }
    #[test]
    fn raycast_tracks_colliders_without_a_simulation_step() {
        use super::*;
        use engine_core::world::Entity;

        let ctx = EngineContext::new();
        let entity = ctx.world.write().spawn(Entity::new("QueryTarget"));
        let mut physics = PhysicsWorld::default();
        physics.add_body(
            entity,
            Vec3::ZERO,
            Quat::IDENTITY,
            &RigidBodyDesc {
                kind: BodyKind::Static,
                ..Default::default()
            },
        );
        let ray_from = Vec3::new(0.0, 5.0, 0.0);
        assert_eq!(
            physics.raycast(ray_from, Vec3::NEG_Y, 10.0).unwrap().entity,
            Some(entity)
        );

        physics.set_body_transform(entity, Vec3::new(10.0, 0.0, 0.0), Quat::IDENTITY);
        assert!(physics.raycast(ray_from, Vec3::NEG_Y, 10.0).is_none());
        assert_eq!(
            physics
                .raycast(ray_from + Vec3::X * 10.0, Vec3::NEG_Y, 10.0)
                .unwrap()
                .entity,
            Some(entity)
        );

        assert!(physics.remove_body(entity));
        assert!(physics
            .raycast(ray_from + Vec3::X * 10.0, Vec3::NEG_Y, 10.0)
            .is_none());
    }
    use super::*;
    use engine_core::world::{Entity, Transform};
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };

    #[test]
    fn test_gravity_and_impact() {
        let ctx = EngineContext::new();
        let impact_payload = Arc::new(std::sync::Mutex::new(None));
        let observed_payload = Arc::clone(&impact_payload);
        ctx.hooks.add_action(
            core_hooks::PHYSICS_IMPACT,
            10,
            "capture_impact_telemetry",
            move |_, payload| {
                *observed_payload.lock().unwrap() = Some(payload.clone());
            },
        );
        let force_payload = Arc::new(std::sync::Mutex::new(None));
        let observed_force = Arc::clone(&force_payload);
        ctx.hooks.add_action(
            "physics.contact_force",
            10,
            "capture_contact_force_telemetry",
            move |_, payload| {
                *observed_force.lock().unwrap() = Some(payload.clone());
            },
        );
        let report_payload = Arc::new(std::sync::Mutex::new(None));
        let observed_report = Arc::clone(&report_payload);
        ctx.hooks.add_action(
            "physics.impact_report",
            10,
            "capture_structural_impact_report",
            move |_, payload| {
                *observed_report.lock().unwrap() = Some(payload.clone());
            },
        );
        let mut phys = PhysicsWorld::default();

        let floor_id = ctx.world.write().spawn(Entity::new("Floor"));
        ctx.world.write().get_mut(floor_id).unwrap().material = Some("rock".into());
        phys.add_body(
            floor_id,
            Vec3::new(0.0, -0.5, 0.0),
            Quat::IDENTITY,
            &RigidBodyDesc {
                kind: BodyKind::Static,
                shape: ColliderShapeDesc::Box {
                    half_extents: [10.0, 0.5, 10.0],
                },
                ..Default::default()
            },
        );

        let box_id = ctx
            .world
            .write()
            .spawn(Entity::new("Crate").with_transform(Transform::from_xyz(0.0, 4.0, 0.0)));
        ctx.world.write().get_mut(box_id).unwrap().material = Some("glass".into());
        phys.add_body(
            box_id,
            Vec3::new(0.0, 4.0, 0.0),
            Quat::IDENTITY,
            &RigidBodyDesc {
                contact_force_threshold_n: 0.0,
                ..Default::default()
            },
        );

        for _ in 0..90 {
            phys.step(&ctx, 1.0 / 60.0);
        }

        let pos = ctx.world.read().get(box_id).unwrap().transform.position;
        assert!(
            pos.y < 1.2 && pos.y > 0.3,
            "Box should rest on floor, got y={}",
            pos.y
        );
        let payload = impact_payload
            .lock()
            .unwrap()
            .clone()
            .expect("impact hook should include collision telemetry");
        assert!(payload["velocity_a_m_s"].is_array());
        assert!(payload["velocity_b_m_s"].is_array());
        assert!(payload["mass_a_kg"].is_number());
        assert!(payload["mass_b_kg"].is_number());
        assert!(payload["relative_speed_m_s"].is_number());
        assert!(payload["contact_point_m"].is_array());
        assert!(payload["contact_normal"].is_array());
        assert!(
            payload["normal_impulse_estimate_n_s"].as_f64().unwrap() > 0.0,
            "{payload}"
        );
        assert!(payload["resolved_impulse_n_s"].is_number());
        assert!(payload["surface_a"].is_string());
        assert!(payload["surface_b"].is_string());
        assert_eq!(payload["is_sensor"], false);
        let force = force_payload
            .lock()
            .unwrap()
            .clone()
            .expect("contact force hook should include resolved force telemetry");
        assert!(
            force["total_force_magnitude_n"].as_f64().unwrap() > 0.0,
            "{force}"
        );
        assert!(force["impulse_estimate_n_s"].as_f64().unwrap() > 0.0);
        let report = report_payload
            .lock()
            .unwrap()
            .clone()
            .expect("impact report hook should carry structural resolution");
        assert!(report["kinetic_energy_j"].is_number());
        assert!(report["damage_delta_b"].is_number());
        assert!(report["outcome_b"].is_string());
        let persisted_damage = ctx
            .world
            .read()
            .get(box_id)
            .and_then(|entity| entity.components.get("ImpactDamage"))
            .and_then(|value| value.as_f64())
            .unwrap_or(0.0);
        assert!(
            persisted_damage > 0.0,
            "impact damage should persist on the contacted material"
        );
    }

    #[test]
    fn test_radial_explosion_and_overlap_sphere() {
        let ctx = EngineContext::new();
        let mut phys = PhysicsWorld::default();
        let id = ctx.world.write().spawn(Entity::new("Barrel"));
        phys.add_body(
            id,
            Vec3::new(2.0, 1.0, 0.0),
            Quat::IDENTITY,
            &RigidBodyDesc::default(),
        );

        let hits = phys.overlap_sphere(Vec3::ZERO, 5.0);
        assert!(hits.contains(&id));

        let affected = phys.apply_radial_explosion(Vec3::ZERO, 8.0, 80.0, 0.6, &ctx);
        assert_eq!(affected, 1);
        phys.step(&ctx, 1.0 / 60.0);
        let vel = phys.velocity(id).unwrap();
        assert!(
            vel.x > 1.0 && vel.y > 0.5,
            "Explosion should launch barrel outward & upward: {:?}",
            vel
        );
    }

    #[test]
    fn test_joints_and_sensor_trigger_hooks() {
        let ctx = EngineContext::new();
        let trigger_hits = Arc::new(AtomicUsize::new(0));
        let th = Arc::clone(&trigger_hits);
        ctx.hooks
            .add_action("physics.trigger_enter", 10, "test_trigger", move |_, _| {
                th.fetch_add(1, Ordering::SeqCst);
            });

        let mut phys = PhysicsWorld::default();
        let anchor = ctx.world.write().spawn(Entity::new("Anchor"));
        let bob = ctx.world.write().spawn(Entity::new("PendulumBob"));
        let sensor = ctx.world.write().spawn(Entity::new("TriggerZone"));

        phys.add_body(
            anchor,
            Vec3::new(0.0, 5.0, 0.0),
            Quat::IDENTITY,
            &RigidBodyDesc {
                kind: BodyKind::Static,
                ..Default::default()
            },
        );
        phys.add_body(
            bob,
            Vec3::new(0.0, 2.0, 0.0),
            Quat::IDENTITY,
            &RigidBodyDesc::default(),
        );
        assert!(phys.add_joint(
            anchor,
            bob,
            JointKind::Spherical,
            Vec3::new(0.0, -3.0, 0.0),
            Vec3::ZERO
        ));
        assert_eq!(phys.joint_count(), 1);

        phys.add_body(
            sensor,
            Vec3::new(0.0, 2.0, 0.0),
            Quat::IDENTITY,
            &RigidBodyDesc {
                kind: BodyKind::Static,
                is_sensor: true,
                shape: ColliderShapeDesc::Box {
                    half_extents: [2.0, 2.0, 2.0],
                },
                ..Default::default()
            },
        );

        for _ in 0..5 {
            phys.step(&ctx, 1.0 / 60.0);
        }
        assert!(
            trigger_hits.load(Ordering::SeqCst) >= 1,
            "Sensor trigger hook should fire"
        );
    }

    #[test]
    fn test_buoyancy_floats_body() {
        let ctx = EngineContext::new();
        let mut phys = PhysicsWorld {
            water_level: Some(2.0),
            ..Default::default()
        };

        let crate_id = ctx.world.write().spawn(Entity::new("FloatingCrate"));
        phys.add_body(
            crate_id,
            Vec3::new(0.0, 0.5, 0.0),
            Quat::IDENTITY,
            &RigidBodyDesc::default(),
        );

        for _ in 0..90 {
            phys.step(&ctx, 1.0 / 60.0);
        }
        let y = ctx.world.read().get(crate_id).unwrap().transform.position.y;
        assert!(
            y > 1.4,
            "Buoyancy should lift crate toward water_level=2.0, got y={}",
            y
        );
    }

    #[test]
    fn test_advanced_character_sweep_slide_antitunnel_camera_and_urban_trimesh() {
        use engine_core::mesh::MeshData;
        use engine_core::world::Entity;

        let ctx = EngineContext::new();
        let mut phys = PhysicsWorld::default();

        // 1. Large 60m x 60m batched urban building wall TriMesh (> 18m, which previously got skipped!)
        // Wall slab spanning x in [-30..30], z in [5..8], y in [0..14]
        let make_box_mesh = |name: &str, min: Vec3, max: Vec3| -> MeshData {
            let mut m = MeshData::cube(1.0);
            m.name = name.into();
            let c = (min + max) * 0.5;
            let s = max - min;
            for v in &mut m.vertices {
                v.position = [
                    c.x + v.position[0] * s.x,
                    c.y + v.position[1] * s.y,
                    c.z + v.position[2] * s.z,
                ];
            }
            m
        };
        let wall_mesh = make_box_mesh(
            "urban_buildings_test",
            Vec3::new(-30.0, 0.0, 5.0),
            Vec3::new(30.0, 14.0, 8.0),
        );
        let thin_wall_mesh = make_box_mesh(
            "urban_thin_wall",
            Vec3::new(-10.0, 0.0, -5.25),
            Vec3::new(10.0, 6.0, -5.0),
        );
        let curb_mesh = make_box_mesh(
            "urban_curb",
            Vec3::new(-4.0, 0.0, 1.5),
            Vec3::new(4.0, 0.22, 3.5),
        );

        {
            let mut w = ctx.world.write();
            let e1 =
                w.spawn(Entity::new("Edifici_Test").with_mesh("urban_buildings_test", "default"));
            let e2 = w.spawn(Entity::new("ThinWall").with_mesh("urban_thin_wall", "default"));
            let e3 = w.spawn(Entity::new("Curb").with_mesh("urban_curb", "default"));
            let _ = (e1, e2, e3);
        }
        {
            ctx.insert_mesh(wall_mesh.name.clone(), wall_mesh);
            ctx.insert_mesh(thin_wall_mesh.name.clone(), thin_wall_mesh);
            ctx.insert_mesh(curb_mesh.name.clone(), curb_mesh);
        }

        let rep = phys.sync_world_static_colliders(&ctx.world.read(), &ctx.asset_registry.read());
        assert_eq!(rep.missing_colliders_repaired, 3);
        assert!(rep.trimesh_triangles >= 36);

        // 2. Walk straight into giant building wall at z=5.0 -> must stop cleanly outside z < 5.0 - radius!
        let mut pos = Vec3::new(0.0, 0.0, 4.0);
        for _ in 0..20 {
            let r = phys.move_character_capsule(
                pos,
                Vec3::new(0.3, 0.0, 0.5),
                0.36,
                1.75,
                0.42,
                46.0,
                1.0 / 60.0,
                None,
            );
            pos = r.position;
        }
        assert!(
            pos.z <= 4.70,
            "Character penetrated giant building wall! pos.z={}",
            pos.z
        );
        assert!(pos.x > 1.0, "Character should wall-slide along +X!");

        // 3. High-speed dash (4.5m in 1 frame) toward 0.25m thin wall at z=-5.0 -> anti-tunneling substeps must block!
        let dash = phys.move_character_capsule(
            Vec3::new(0.0, 0.0, -3.5),
            Vec3::new(0.0, 0.0, -4.5),
            0.36,
            1.75,
            0.42,
            46.0,
            1.0 / 60.0,
            None,
        );
        assert!(
            dash.position.z >= -5.05,
            "Dash tunneled through thin wall! z={}",
            dash.position.z
        );

        // 4. Autostep onto 0.22m Palermo sidewalk curb
        let step_res = phys.move_character_capsule(
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(0.0, 0.0, 1.2),
            0.36,
            1.75,
            0.42,
            46.0,
            1.0 / 60.0,
            None,
        );
        assert!(
            step_res.position.y >= 0.18,
            "Character should autostep onto 0.22m curb, y={}",
            step_res.position.y
        );

        // 5. Camera spring-arm sphere-cast must pull forward in front of z=5.0 wall!
        let cam = phys.resolve_camera_spring_arm(
            Vec3::new(0.0, 1.5, 4.0),
            Vec3::new(0.0, 1.5, 9.0),
            0.24,
            None,
        );
        assert!(
            cam.z < 5.0,
            "Camera clipped behind building wall! cam.z={}",
            cam.z
        );
    }

    #[test]
    fn static_collider_sync_uses_generic_character_collision_roles() {
        use super::*;
        use engine_core::world::Entity;

        let ctx = EngineContext::new();
        let mut physics = PhysicsWorld::default();
        ctx.insert_mesh("role_test_cube", MeshData::cube(1.0));
        let (root_id, visual_id, child_untagged_id, tagged_part_id, wall_id) = {
            let mut world = ctx.world.write();
            let root = world.spawn(
                Entity::new("FighterRoot")
                    .with_mesh("role_test_cube", "default")
                    .with_tag("CharacterRoot"),
            );
            let visual = world.spawn(
                Entity::new("FighterMesh")
                    .with_mesh("role_test_cube", "default")
                    .with_tag("CharacterVisual"),
            );
            let mut child_untagged = Entity::new("SkeletalChild")
                .with_mesh("role_test_cube", "default");
            child_untagged.parent = Some(root);
            child_untagged.class_name = "SkeletalCharacterPart".into();
            let child_untagged_id = world.spawn(child_untagged);
            let tagged_part_id = world.spawn(
                Entity::new("CharacterMesh_Part_0")
                    .with_mesh("role_test_cube", "default")
                    .with_tag("SkeletalCharacterPart"),
            );
            let wall = world.spawn(Entity::new("StoneWall").with_mesh("role_test_cube", "default"));
            (root, visual, child_untagged_id, tagged_part_id, wall)
        };

        physics.sync_world_static_colliders(&ctx.world.read(), &ctx.asset_registry.read());

        assert!(
            !physics.has_body(root_id),
            "character roots need their dedicated controller/body path"
        );
        assert!(
            !physics.has_body(visual_id),
            "skeletal render parts must not become duplicate static colliders"
        );
        assert!(
            !physics.has_body(child_untagged_id),
            "children of CharacterRoot must never become static colliders at origin"
        );
        assert!(
            !physics.has_body(tagged_part_id),
            "SkeletalCharacterPart render meshes must never become static colliders"
        );
        assert!(
            physics.has_body(wall_id),
            "ordinary environment meshes still need colliders"
        );
    }

    #[test]
    fn static_mesh_collider_follows_replacement_and_registry_eviction() {
        let ctx = EngineContext::new();
        let mut physics = PhysicsWorld::default();
        ctx.insert_mesh("changeable", MeshData::cube(1.0));
        let entity = ctx.world.write().spawn(
            engine_core::world::Entity::new("ChangeableMesh").with_mesh("changeable", "default"),
        );
        let ray_start = Vec3::new(1.5, 5.0, 0.0);

        assert_eq!(
            physics
                .sync_world_static_colliders(&ctx.world.read(), &ctx.asset_registry.read())
                .missing_colliders_repaired,
            1
        );
        assert!(physics.raycast(ray_start, Vec3::NEG_Y, 10.0).is_none());
        assert_eq!(
            physics
                .sync_world_static_colliders(&ctx.world.read(), &ctx.asset_registry.read())
                .missing_colliders_repaired,
            0
        );

        ctx.insert_mesh("changeable", MeshData::cube(4.0));
        assert_eq!(
            physics
                .sync_world_static_colliders(&ctx.world.read(), &ctx.asset_registry.read())
                .missing_colliders_repaired,
            1
        );
        assert_eq!(
            physics
                .raycast(ray_start, Vec3::NEG_Y, 10.0)
                .unwrap()
                .entity,
            Some(entity)
        );

        assert!(ctx.remove_mesh("changeable"));
        physics.sync_world_static_colliders(&ctx.world.read(), &ctx.asset_registry.read());
        assert!(!physics.has_body(entity));
        assert!(physics.raycast(ray_start, Vec3::NEG_Y, 10.0).is_none());
    }

    #[test]
    fn stationary_grounded_capsule_does_not_creep_upward() {
        let mut phys = PhysicsWorld::default();
        phys.add_body(
            engine_core::world::EntityId::from_u128(9991),
            Vec3::new(0.0, -0.5, 0.0),
            Quat::IDENTITY,
            &RigidBodyDesc {
                kind: BodyKind::Static,
                shape: ColliderShapeDesc::Box {
                    half_extents: [20.0, 0.5, 20.0],
                },
                ..Default::default()
            },
        );
        // Start at CONTROLLER_OFFSET_M (0.02) resting clearance above the y=0 floor,
        // settle over 2 frames, then verify 120 stationary frames stay grounded with zero upward creep.
        let mut pos = Vec3::new(0.0, 0.02, 0.0);
        let grav_step = Vec3::new(0.0, -0.004, 0.0);
        for _ in 0..2 {
            let settle = phys.move_character_capsule_stateful(
                pos,
                grav_step,
                0.36,
                1.78,
                0.40,
                46.0,
                true,
                1.0 / 60.0,
                None,
            );
            assert!(settle.grounded, "settle not grounded: {settle:?}");
            pos = settle.position;
        }
        let settled_y = pos.y;
        for iter in 0..120 {
            let step = phys.move_character_capsule_stateful(
                pos,
                grav_step,
                0.36,
                1.78,
                0.40,
                46.0,
                true,
                1.0 / 60.0,
                None,
            );
            assert!(
                step.grounded,
                "not grounded at iter {iter}, pos={pos:?}, step={step:?}"
            );
            pos = step.position;
        }
        assert!(
            (pos.y - settled_y).abs() < 1e-4,
            "Idle capsule crept vertically: settled={settled_y:.5}, after_120_frames={:.5}",
            pos.y
        );

        // Also check a 3-degree sloped floor (simulating Palermo LiDAR triangles)
        let mut slope_phys = PhysicsWorld::default();
        slope_phys.add_body(
            engine_core::world::EntityId::from_u128(9992),
            Vec3::new(0.0, -0.5, 0.0),
            Quat::from_rotation_x(3.0_f32.to_radians()),
            &RigidBodyDesc {
                kind: BodyKind::Static,
                shape: ColliderShapeDesc::Box {
                    half_extents: [20.0, 0.5, 20.0],
                },
                ..Default::default()
            },
        );
        let mut spos = Vec3::new(0.0, 0.05, 0.0);
        let mut s_grounded = false;
        for _ in 0..15 {
            let s = slope_phys.move_character_capsule_stateful(
                spos,
                grav_step,
                0.36,
                1.78,
                0.40,
                46.0,
                s_grounded,
                1.0 / 60.0,
                None,
            );
            spos = s.position;
            s_grounded = s.grounded;
        }
        assert!(s_grounded, "slope failed to settle onto ground");
        let slope_settled_y = spos.y;
        for iter in 0..120 {
            let s = slope_phys.move_character_capsule_stateful(
                spos,
                grav_step,
                0.36,
                1.78,
                0.40,
                46.0,
                true,
                1.0 / 60.0,
                None,
            );
            assert!(s.grounded, "slope not grounded at iter {iter}: {s:?}");
            spos = s.position;
        }
        assert!(
            (spos.y - slope_settled_y).abs() < 1e-4,
            "Sloped idle capsule crept vertically: settled={slope_settled_y:.5}, after_120_frames={:.5}",
            spos.y
        );
    }
}
