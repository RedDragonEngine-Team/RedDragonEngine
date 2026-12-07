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
pub mod impact;
pub mod material_physics;
pub mod materials;
pub mod precision;
pub mod prefab;
pub mod queries;
pub mod simulation;
pub mod structural_destruction;
pub mod vehicle;
pub mod xpbd;
#[cfg(test)]
mod tests_precision;
#[cfg(test)]
mod tests_validation;

use engine_core::hooks::core_hooks;
use engine_core::material::Material;
use engine_core::mesh::MeshData;
use engine_core::world::EntityId;
use engine_core::EngineContext;
use glam::{Quat, Vec3};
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
    Revolute { axis: [f32; 3] },
    Spherical,
    Prismatic { axis: [f32; 3] },
    Spring { rest_length: f32, stiffness: f32, damping: f32 },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RigidBodyDesc {
    pub kind: BodyKind,
    pub shape: ColliderShapeDesc,
    pub mass: f32,
    pub friction: f32,
    pub restitution: f32,
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub gravity_scale: f32,
    pub ccd_enabled: bool,
    pub is_sensor: bool,
    pub lock_rotations: bool,
    pub lock_translations: bool,
    pub layer: PhysicsLayer,
}

impl Default for RigidBodyDesc {
    fn default() -> Self {
        Self {
            kind: BodyKind::Dynamic,
            shape: ColliderShapeDesc::Box { half_extents: [0.5, 0.5, 0.5] },
            mass: 10.0,
            friction: 0.6,
            restitution: 0.2,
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
        let density_scale = (mat.physical.density_kg_m3 / 500.0).clamp(0.5, 40.0);
        Self {
            kind,
            shape,
            mass: (8.0 * density_scale).clamp(1.0, 200.0),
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

pub struct PhysicsWorld {
    pub gravity: Vec3,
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
    sensor_colliders: HashSet<ColliderHandle>,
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
            sensor_colliders: HashSet::new(),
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

    /// Lazily synchronizes the spatial `QueryPipeline` BVH only when colliders were added/removed/stepped.
    pub fn refresh_queries(&mut self) {
        if self.query_dirty {
            self.query_pipeline.update(&self.collider_set);
            self.query_dirty = false;
        }
    }

    /// Removes a rigid body, its colliders, and any attached joints.
    pub fn remove_body(&mut self, entity: EntityId) -> bool {
        if let Some(handle) = self.entity_to_body.remove(&entity) {
            self.collider_to_entity.retain(|ch, &mut eid| {
                if eid == entity {
                    self.sensor_colliders.remove(ch);
                    false
                } else {
                    true
                }
            });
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
        let ext = (aabb.extents() * scale.abs()).max(Vec3::splat(0.15));
        self.add_body(
            entity,
            position + aabb.center() * scale,
            rotation,
            &RigidBodyDesc {
                kind,
                shape: ColliderShapeDesc::Box { half_extents: ext.to_array() },
                ..Default::default()
            },
        );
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
        let verts: Vec<Point<Real>> = mesh
            .vertices
            .iter()
            .map(|v| point![v.position[0] * scale.x, v.position[1] * scale.y, v.position[2] * scale.z])
            .collect();
        let tris: Vec<[u32; 3]> = mesh
            .indices
            .as_chunks::<3>().0.iter()
            .map(|c| [c[0], c[1], c[2]])
            .collect();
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
            .active_events(ActiveEvents::COLLISION_EVENTS)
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
        let mut builder = match desc.kind {
            BodyKind::Static => RigidBodyBuilder::fixed(),
            BodyKind::Dynamic => RigidBodyBuilder::dynamic(),
            BodyKind::Kinematic => RigidBodyBuilder::kinematic_position_based(),
        };
        let rot = rapier3d::na::UnitQuaternion::from_quaternion(rapier3d::na::Quaternion::new(
            rotation.w, rotation.x, rotation.y, rotation.z,
        ));
        builder = builder
            .translation(vector![position.x, position.y, position.z])
            .rotation(rot.scaled_axis())
            .linear_damping(desc.linear_damping)
            .angular_damping(desc.angular_damping)
            .gravity_scale(desc.gravity_scale)
            .ccd_enabled(desc.ccd_enabled);

        if desc.lock_rotations {
            builder = builder.lock_rotations();
        }
        if desc.lock_translations {
            builder = builder.lock_translations();
        }

        let body_handle = self.rigid_body_set.insert(builder.build());

        let mut col_builder = match desc.shape {
            ColliderShapeDesc::Box { half_extents: h } => ColliderBuilder::cuboid(h[0], h[1], h[2]),
            ColliderShapeDesc::Sphere { radius } => ColliderBuilder::ball(radius),
            ColliderShapeDesc::CapsuleY { half_height, radius } => {
                ColliderBuilder::capsule_y(half_height, radius)
            }
            ColliderShapeDesc::CylinderY { half_height, radius } => {
                ColliderBuilder::cylinder(half_height, radius)
            }
            ColliderShapeDesc::ConeY { half_height, radius } => {
                ColliderBuilder::cone(half_height, radius)
            }
        };
        let groups = InteractionGroups::new(Group::from_bits_truncate(desc.layer as u32), Group::ALL);
        col_builder = col_builder
            .friction(desc.friction)
            .restitution(desc.restitution)
            .mass(desc.mass.max(0.001))
            .sensor(desc.is_sensor)
            .collision_groups(groups)
            .active_events(ActiveEvents::COLLISION_EVENTS);

        let col_handle =
            self.collider_set
                .insert_with_parent(col_builder.build(), body_handle, &mut self.rigid_body_set);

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
        let (Some(&ha), Some(&hb)) = (self.entity_to_body.get(&entity_a), self.entity_to_body.get(&entity_b)) else {
            return false;
        };
        let pa = point![anchor_a.x, anchor_a.y, anchor_a.z];
        let pb = point![anchor_b.x, anchor_b.y, anchor_b.z];
        let joint: GenericJoint = match kind {
            JointKind::Fixed => FixedJointBuilder::new().local_anchor1(pa).local_anchor2(pb).build().into(),
            JointKind::Revolute { axis } => {
                let ax = UnitVector::new_normalize(vector![axis[0], axis[1], axis[2]]);
                RevoluteJointBuilder::new(ax).local_anchor1(pa).local_anchor2(pb).build().into()
            }
            JointKind::Spherical => SphericalJointBuilder::new().local_anchor1(pa).local_anchor2(pb).build().into(),
            JointKind::Prismatic { axis } => {
                let ax = UnitVector::new_normalize(vector![axis[0], axis[1], axis[2]]);
                PrismaticJointBuilder::new(ax).local_anchor1(pa).local_anchor2(pb).build().into()
            }
            JointKind::Spring { rest_length, stiffness, damping } => {
                SpringJointBuilder::new(rest_length, stiffness, damping)
                    .local_anchor1(pa)
                    .local_anchor2(pb)
                    .build()
                    .into()
            }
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

    pub fn apply_torque_impulse(&mut self, entity: EntityId, torque: Vec3) {
        if let Some(&h) = self.entity_to_body.get(&entity) {
            if let Some(body) = self.rigid_body_set.get_mut(h) {
                body.apply_torque_impulse(vector![torque.x, torque.y, torque.z], true);
            }
        }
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
        if !position.is_finite() || !rotation.is_finite() {
            return;
        }
        if let Some(&h) = self.entity_to_body.get(&entity) {
            if let Some(body) = self.rigid_body_set.get_mut(h) {
                body.set_translation(vector![position.x, position.y, position.z], true);
                let q = rotation.normalize();
                let rot = rapier3d::na::UnitQuaternion::from_quaternion(
                    rapier3d::na::Quaternion::new(q.w, q.x, q.y, q.z),
                );
                body.set_rotation(rot, true);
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

    pub fn raycast(&self, origin: Vec3, dir: Vec3, max_dist: f32) -> Option<RaycastHit> {
        if !origin.is_finite() || !dir.is_finite() || !max_dist.is_finite() || max_dist <= 0.0 {
            return None;
        }
        let dir = dir.normalize_or_zero();
        if dir.length_squared() < 1e-6 {
            return None;
        }
        let ray = Ray::new(point![origin.x, origin.y, origin.z], vector![dir.x, dir.y, dir.z]);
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

    /// Step physics (with Time Scale & optional Water Buoyancy), sync transforms to `World`,
    /// and emit `physics.impact`, `physics.trigger_enter`, and `physics.trigger_exit` hooks.
    pub fn step(&mut self, ctx: &EngineContext, dt: f32) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let _guard = ctx.profiler.scope("physics.step", "Physics");
        let ts = if self.time_scale.is_finite() { self.time_scale.clamp(0.05, 4.0) } else { 1.0 };
        let scaled_dt = (dt * ts).clamp(1.0 / 240.0, 1.0 / 20.0);
        self.integration_parameters.dt = scaled_dt;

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
        let (contact_force_send, _contact_force_recv) = rapier3d::crossbeam::channel::unbounded();
        let event_handler = ChannelEventCollector::new(collision_send, contact_force_send);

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
            &(),
            &event_handler,
        );

        // Sync transforms back to World
        {
            let mut world = ctx.world.write();
            for (&entity_id, &body_handle) in &self.entity_to_body {
                if let (Some(entity), Some(body)) =
                    (world.get_mut(entity_id), self.rigid_body_set.get(body_handle))
                {
                    let t = body.translation();
                    let r = body.rotation();
                    entity.transform.position = Vec3::new(t.x, t.y, t.z);
                    entity.transform.rotation = Quat::from_xyzw(r.i, r.j, r.k, r.w);
                }
            }
        }

        // Dispatch collision & sensor trigger hooks
        while let Ok(evt) = collision_recv.try_recv() {
            match evt {
                CollisionEvent::Started(c1, c2, flags) => {
                    let e1 = self.collider_to_entity.get(&c1).map(|u| u.to_string());
                    let e2 = self.collider_to_entity.get(&c2).map(|u| u.to_string());
                    let is_sensor = flags.contains(CollisionEventFlags::SENSOR)
                        || self.sensor_colliders.contains(&c1)
                        || self.sensor_colliders.contains(&c2);
                    let hook = if is_sensor {
                        "physics.trigger_enter"
                    } else {
                        core_hooks::PHYSICS_IMPACT
                    };
                    ctx.hooks.do_action(
                        hook,
                        "engine_physics",
                        &json!({ "entity_a": e1, "entity_b": e2 }),
                    );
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
    use super::*;
    use engine_core::world::{Entity, Transform};
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };

    #[test]
    fn test_gravity_and_impact() {
        let ctx = EngineContext::new();
        let mut phys = PhysicsWorld::default();

        let floor_id = ctx.world.write().spawn(Entity::new("Floor"));
        phys.add_body(
            floor_id,
            Vec3::new(0.0, -0.5, 0.0),
            Quat::IDENTITY,
            &RigidBodyDesc {
                kind: BodyKind::Static,
                shape: ColliderShapeDesc::Box { half_extents: [10.0, 0.5, 10.0] },
                ..Default::default()
            },
        );

        let box_id = ctx
            .world
            .write()
            .spawn(Entity::new("Crate").with_transform(Transform::from_xyz(0.0, 4.0, 0.0)));
        phys.add_body(box_id, Vec3::new(0.0, 4.0, 0.0), Quat::IDENTITY, &RigidBodyDesc::default());

        for _ in 0..90 {
            phys.step(&ctx, 1.0 / 60.0);
        }

        let pos = ctx.world.read().get(box_id).unwrap().transform.position;
        assert!(pos.y < 1.2 && pos.y > 0.3, "Box should rest on floor, got y={}", pos.y);
    }

    #[test]
    fn test_radial_explosion_and_overlap_sphere() {
        let ctx = EngineContext::new();
        let mut phys = PhysicsWorld::default();
        let id = ctx.world.write().spawn(Entity::new("Barrel"));
        phys.add_body(id, Vec3::new(2.0, 1.0, 0.0), Quat::IDENTITY, &RigidBodyDesc::default());

        let hits = phys.overlap_sphere(Vec3::ZERO, 5.0);
        assert!(hits.contains(&id));

        let affected = phys.apply_radial_explosion(Vec3::ZERO, 8.0, 80.0, 0.6, &ctx);
        assert_eq!(affected, 1);
        phys.step(&ctx, 1.0 / 60.0);
        let vel = phys.velocity(id).unwrap();
        assert!(vel.x > 1.0 && vel.y > 0.5, "Explosion should launch barrel outward & upward: {:?}", vel);
    }

    #[test]
    fn test_joints_and_sensor_trigger_hooks() {
        let ctx = EngineContext::new();
        let trigger_hits = Arc::new(AtomicUsize::new(0));
        let th = Arc::clone(&trigger_hits);
        ctx.hooks.add_action("physics.trigger_enter", 10, "test_trigger", move |_, _| {
            th.fetch_add(1, Ordering::SeqCst);
        });

        let mut phys = PhysicsWorld::default();
        let anchor = ctx.world.write().spawn(Entity::new("Anchor"));
        let bob = ctx.world.write().spawn(Entity::new("PendulumBob"));
        let sensor = ctx.world.write().spawn(Entity::new("TriggerZone"));

        phys.add_body(anchor, Vec3::new(0.0, 5.0, 0.0), Quat::IDENTITY, &RigidBodyDesc { kind: BodyKind::Static, ..Default::default() });
        phys.add_body(bob, Vec3::new(0.0, 2.0, 0.0), Quat::IDENTITY, &RigidBodyDesc::default());
        assert!(phys.add_joint(anchor, bob, JointKind::Spherical, Vec3::new(0.0, -3.0, 0.0), Vec3::ZERO));
        assert_eq!(phys.joint_count(), 1);

        phys.add_body(
            sensor,
            Vec3::new(0.0, 2.0, 0.0),
            Quat::IDENTITY,
            &RigidBodyDesc {
                kind: BodyKind::Static,
                is_sensor: true,
                shape: ColliderShapeDesc::Box { half_extents: [2.0, 2.0, 2.0] },
                ..Default::default()
            },
        );

        for _ in 0..5 {
            phys.step(&ctx, 1.0 / 60.0);
        }
        assert!(trigger_hits.load(Ordering::SeqCst) >= 1, "Sensor trigger hook should fire");
    }

    #[test]
    fn test_buoyancy_floats_body() {
        let ctx = EngineContext::new();
        let mut phys = PhysicsWorld {
            water_level: Some(2.0),
            ..Default::default()
        };

        let crate_id = ctx.world.write().spawn(Entity::new("FloatingCrate"));
        phys.add_body(crate_id, Vec3::new(0.0, 0.5, 0.0), Quat::IDENTITY, &RigidBodyDesc::default());

        for _ in 0..90 {
            phys.step(&ctx, 1.0 / 60.0);
        }
        let y = ctx.world.read().get(crate_id).unwrap().transform.position.y;
        assert!(y > 1.4, "Buoyancy should lift crate toward water_level=2.0, got y={}", y);
    }
}
