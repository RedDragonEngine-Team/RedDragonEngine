//! Advanced Rapier3D Collision Foundation (`engine_physics::advanced_colliders`):
//! - Deterministic `ObjectChannel` & `CollisionPreset` -> Rapier `InteractionGroups` bitmask bridge
//! - Native VHACD Convex Decomposition (`ColliderBuilder::convex_decomposition_with_params`)
//! - Exact Convex Hull, Compound Collider (`UCX_`/`UBX_`/`USP_`/`UCP_`), and Terrain Heightfield colliders
//! - Unified Capsule Sweep Test / Shape Cast (TOI) on `QueryPipeline`

use crate::collision_system::{
    AutoConvexParams, CollisionPreset, CollisionResponse, ObjectChannel,
};
use crate::{BodyKind, ColliderShapeDesc, PhysicsWorld, RaycastHit, RigidBodyDesc};
use engine_core::mesh::MeshData;
use engine_core::world::EntityId;
use glam::{Quat, Vec3};
use rapier3d::parry::transformation::vhacd::VHACDParameters;
use rapier3d::prelude::*;

/// Transform + collision channel/preset descriptor passed to advanced Rapier3D collider builders.
#[derive(Debug, Clone, Copy)]
pub struct ColliderPlacement {
    pub position: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
    pub channel: ObjectChannel,
    pub preset: CollisionPreset,
}

impl Default for ColliderPlacement {
    fn default() -> Self {
        Self {
            position: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
            channel: ObjectChannel::WorldStatic,
            preset: CollisionPreset::BlockAll,
        }
    }
}

/// Maps an `ObjectChannel` to its dedicated Rapier3D collision group bit (`Group`).
pub fn object_channel_to_group(ch: ObjectChannel) -> Group {
    let bit = match ch {
        ObjectChannel::WorldStatic => 1 << 0,
        ObjectChannel::WorldDynamic => 1 << 1,
        ObjectChannel::Pawn => 1 << 2,
        ObjectChannel::Projectile => 1 << 3,
        ObjectChannel::Interactable => 1 << 4,
        ObjectChannel::Destructible => 1 << 5,
        ObjectChannel::Hitbox => 1 << 6,
        ObjectChannel::Vehicle => 1 << 7,
    };
    Group::from_bits_truncate(bit)
}

/// Converts a UE5-style `(ObjectChannel, CollisionPreset)` pair into deterministic Rapier3D `InteractionGroups`.
pub fn preset_to_interaction_groups(
    channel: ObjectChannel,
    preset: CollisionPreset,
) -> InteractionGroups {
    const ALL_CHANNELS: [ObjectChannel; 8] = [
        ObjectChannel::WorldStatic,
        ObjectChannel::WorldDynamic,
        ObjectChannel::Pawn,
        ObjectChannel::Projectile,
        ObjectChannel::Interactable,
        ObjectChannel::Destructible,
        ObjectChannel::Hitbox,
        ObjectChannel::Vehicle,
    ];
    let membership = object_channel_to_group(channel);
    let mut filter = Group::NONE;
    for other in ALL_CHANNELS {
        if preset.response_to(other) != CollisionResponse::Ignore {
            filter |= object_channel_to_group(other);
        }
    }
    InteractionGroups::new(membership, filter)
}

fn glam_to_rapier_iso(pos: Vec3, rot: Quat) -> Isometry<Real> {
    let q = rapier3d::na::UnitQuaternion::from_quaternion(rapier3d::na::Quaternion::new(
        rot.w, rot.x, rot.y, rot.z,
    ));
    Isometry::from_parts(Translation::new(pos.x, pos.y, pos.z), q)
}

fn shape_desc_to_shared(desc: &ColliderShapeDesc) -> SharedShape {
    match *desc {
        ColliderShapeDesc::Box { half_extents: h } => SharedShape::cuboid(h[0], h[1], h[2]),
        ColliderShapeDesc::Sphere { radius } => SharedShape::ball(radius),
        ColliderShapeDesc::CapsuleY {
            half_height,
            radius,
        } => SharedShape::capsule_y(half_height, radius),
        ColliderShapeDesc::CylinderY {
            half_height,
            radius,
        } => SharedShape::cylinder(half_height, radius),
        ColliderShapeDesc::ConeY {
            half_height,
            radius,
        } => SharedShape::cone(half_height, radius),
    }
}

impl PhysicsWorld {
    /// Builds a single convex hull collider from any `MeshData` (fast, safe for dynamic rigid bodies!).
    pub fn add_convex_hull_body(
        &mut self,
        entity: EntityId,
        mesh: &MeshData,
        placement: ColliderPlacement,
        desc: &RigidBodyDesc,
    ) -> bool {
        if mesh.vertices.len() < 4 {
            return false;
        }
        let s = placement.scale;
        let pts: Vec<Point<Real>> = mesh
            .vertices
            .iter()
            .map(|v| {
                point![
                    v.position[0] * s.x,
                    v.position[1] * s.y,
                    v.position[2] * s.z
                ]
            })
            .collect();
        let Some(col_builder) = ColliderBuilder::convex_hull(&pts) else {
            return false;
        };
        self.insert_advanced_collider(entity, placement, col_builder, desc);
        true
    }

    /// Runs native Rapier3D VHACD Convex Decomposition (`AutoConvexParams`) on a concave `MeshData`,
    /// producing a verified multi-hull compound collider suitable for doorways, vehicles, and dynamic props!
    pub fn add_convex_decomposition_body(
        &mut self,
        entity: EntityId,
        mesh: &MeshData,
        params: AutoConvexParams,
        placement: ColliderPlacement,
        desc: &RigidBodyDesc,
    ) -> bool {
        if mesh.vertices.len() < 4 || mesh.indices.len() < 3 {
            return false;
        }
        let s = placement.scale;
        let pts: Vec<Point<Real>> = mesh
            .vertices
            .iter()
            .map(|v| {
                point![
                    v.position[0] * s.x,
                    v.position[1] * s.y,
                    v.position[2] * s.z
                ]
            })
            .collect();
        let tris: Vec<[u32; 3]> = mesh
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|c| [c[0], c[1], c[2]])
            .collect();
        if tris.is_empty() {
            return false;
        }
        let vhacd = VHACDParameters {
            max_convex_hulls: params.hull_count.clamp(1, 32),
            resolution: (params.hull_precision / 1_500).clamp(16, 64),
            ..Default::default()
        };
        let col_builder = ColliderBuilder::convex_decomposition_with_params(&pts, &tris, &vhacd);
        self.insert_advanced_collider(entity, placement, col_builder, desc);
        true
    }

    /// Builds a compound collider from multiple local-space sub-shapes (ideal for `UCX_`/`UBX_`/`USP_`/`UCP_` imports).
    pub fn add_compound_body(
        &mut self,
        entity: EntityId,
        parts: &[(Vec3, Quat, ColliderShapeDesc)],
        placement: ColliderPlacement,
        desc: &RigidBodyDesc,
    ) -> bool {
        if parts.is_empty() {
            return false;
        }
        let shapes: Vec<(Isometry<Real>, SharedShape)> = parts
            .iter()
            .map(|(p, r, s)| (glam_to_rapier_iso(*p, *r), shape_desc_to_shared(s)))
            .collect();
        let col_builder = ColliderBuilder::compound(shapes);
        self.insert_advanced_collider(entity, placement, col_builder, desc);
        true
    }

    /// Builds a static Rapier3D `Heightfield` collider directly from a sculpted `Terrain` grid!
    pub fn add_heightfield_body(
        &mut self,
        entity: EntityId,
        position: Vec3,
        heights_row_major: &[f32],
        nrows: usize,
        ncols: usize,
        scale: Vec3,
    ) -> bool {
        if nrows < 2 || ncols < 2 || heights_row_major.len() < nrows * ncols {
            return false;
        }
        let mat =
            rapier3d::na::DMatrix::from_fn(nrows, ncols, |r, c| heights_row_major[r * ncols + c]);
        let col_builder = ColliderBuilder::heightfield(mat, vector![scale.x, scale.y, scale.z]);
        let desc = RigidBodyDesc {
            kind: BodyKind::Static,
            ..Default::default()
        };
        let placement = ColliderPlacement {
            position,
            ..Default::default()
        };
        self.insert_advanced_collider(entity, placement, col_builder, &desc);
        true
    }

    /// Performs a continuous Capsule Sweep / Shape Cast (Time-of-Impact) against the unified Rapier3D `QueryPipeline`.
    pub fn shape_cast_capsule(
        &mut self,
        origin: Vec3,
        dir: Vec3,
        max_toi: f32,
        half_height: f32,
        radius: f32,
        ignore_entity: Option<EntityId>,
    ) -> Option<RaycastHit> {
        self.refresh_queries();
        let dir_n = dir.normalize_or_zero();
        if dir_n.length_squared() < 1e-6 {
            return None;
        }
        let shape = Capsule::new_y(half_height.max(0.05), radius.max(0.05));
        let shape_pos = Isometry::translation(origin.x, origin.y, origin.z);
        let shape_vel = vector![dir_n.x, dir_n.y, dir_n.z];
        let mut filter = QueryFilter::default().exclude_sensors();
        if let Some(eid) = ignore_entity {
            if let Some(&bh) = self.entity_to_body.get(&eid) {
                filter = filter.exclude_rigid_body(bh);
            }
        }
        let opts = rapier3d::parry::query::ShapeCastOptions {
            max_time_of_impact: max_toi,
            target_distance: 0.0,
            stop_at_penetration: true,
            compute_impact_geometry_on_penetration: true,
        };
        self.query_pipeline
            .cast_shape(
                &self.rigid_body_set,
                &self.collider_set,
                &shape_pos,
                &shape_vel,
                &shape,
                opts,
                filter,
            )
            .map(|(col_h, hit)| {
                let entity = self.collider_to_entity.get(&col_h).copied();
                let pt = hit.witness1;
                let n = hit.normal1;
                RaycastHit {
                    entity,
                    point: Vec3::new(pt.x, pt.y, pt.z),
                    normal: Vec3::new(n.x, n.y, n.z),
                    distance: hit.time_of_impact,
                }
            })
    }

    fn insert_advanced_collider(
        &mut self,
        entity: EntityId,
        placement: ColliderPlacement,
        col_builder: ColliderBuilder,
        desc: &RigidBodyDesc,
    ) {
        self.remove_body(entity);
        let mut rb = match desc.kind {
            BodyKind::Static => RigidBodyBuilder::fixed(),
            BodyKind::Dynamic => RigidBodyBuilder::dynamic(),
            BodyKind::Kinematic => RigidBodyBuilder::kinematic_position_based(),
        };
        let rot = rapier3d::na::UnitQuaternion::from_quaternion(rapier3d::na::Quaternion::new(
            placement.rotation.w,
            placement.rotation.x,
            placement.rotation.y,
            placement.rotation.z,
        ));
        rb = rb
            .translation(vector![
                placement.position.x,
                placement.position.y,
                placement.position.z
            ])
            .rotation(rot.scaled_axis())
            .linear_damping(desc.linear_damping)
            .angular_damping(desc.angular_damping)
            .gravity_scale(desc.gravity_scale)
            .ccd_enabled(desc.ccd_enabled);
        let body_handle = self.rigid_body_set.insert(rb.build());

        let groups = preset_to_interaction_groups(placement.channel, placement.preset);
        let col = col_builder
            .friction(desc.friction)
            .restitution(desc.restitution)
            .collision_groups(groups)
            .sensor(desc.is_sensor)
            .active_events(ActiveEvents::COLLISION_EVENTS)
            .build();
        let col_handle =
            self.collider_set
                .insert_with_parent(col, body_handle, &mut self.rigid_body_set);
        if desc.is_sensor {
            self.sensor_colliders.insert(col_handle);
        }
        self.entity_to_body.insert(entity, body_handle);
        self.collider_to_entity.insert(col_handle, entity);
        self.query_dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn test_vhacd_heightfield_compound_and_capsule_sweep() {
        let mut pw = PhysicsWorld::default();
        let floor_id = Uuid::new_v4();
        let heights = vec![0.0f32; 9];
        assert!(pw.add_heightfield_body(
            floor_id,
            Vec3::ZERO,
            &heights,
            3,
            3,
            Vec3::new(20.0, 1.0, 20.0)
        ));

        let hit = pw.shape_cast_capsule(Vec3::new(0.0, 3.0, 0.0), -Vec3::Y, 10.0, 0.5, 0.35, None);
        assert!(
            hit.is_some(),
            "Capsule sweep should hit Terrain heightfield"
        );
        assert_eq!(hit.unwrap().entity, Some(floor_id));

        let cube = MeshData::cube(1.0);
        let vhacd_id = Uuid::new_v4();
        assert!(pw.add_convex_decomposition_body(
            vhacd_id,
            &cube,
            AutoConvexParams::default(),
            ColliderPlacement {
                position: Vec3::new(4.0, 0.5, 0.0),
                channel: ObjectChannel::WorldDynamic,
                preset: CollisionPreset::BlockAllDynamic,
                ..Default::default()
            },
            &RigidBodyDesc::default(),
        ));

        let comp_id = Uuid::new_v4();
        assert!(pw.add_compound_body(
            comp_id,
            &[
                (
                    Vec3::new(-0.5, 0.0, 0.0),
                    Quat::IDENTITY,
                    ColliderShapeDesc::Box {
                        half_extents: [0.25, 0.5, 0.25]
                    }
                ),
                (
                    Vec3::new(0.5, 0.0, 0.0),
                    Quat::IDENTITY,
                    ColliderShapeDesc::Sphere { radius: 0.35 }
                ),
            ],
            ColliderPlacement {
                position: Vec3::new(-4.0, 0.5, 0.0),
                channel: ObjectChannel::Interactable,
                preset: CollisionPreset::Interactable,
                ..Default::default()
            },
            &RigidBodyDesc {
                kind: BodyKind::Static,
                ..Default::default()
            },
        ));
    }
}
