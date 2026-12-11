//! Unified Spatial Query Engine, Camera Boom Collision & Placement Validator (`engine_physics::queries`).
//! Powered directly by Rapier3D / Parry3D `QueryPipeline` — zero duplicate raycast/BVH implementations.

use crate::precision::PrecisionProfile;
use crate::{PhysicsWorld, RaycastHit};
use engine_core::world::EntityId;
use glam::{Quat, Vec3};
use rapier3d::prelude::*;

/// Closest-point distance query result on any collider in `PhysicsWorld`.
#[derive(Debug, Clone, Copy)]
pub struct ClosestPointHit {
    pub entity: Option<EntityId>,
    pub point: Vec3,
    pub distance: f32,
    pub is_inside: bool,
}

/// Result of 3rd-person Camera Boom collision resolution.
#[derive(Debug, Clone, Copy)]
pub struct CameraBoomResult {
    pub resolved_pos: Vec3,
    pub obstructed: bool,
    pub distance: f32,
}

/// Placement & Assembly geometric validation result.
#[derive(Debug, Clone)]
pub struct PlacementValidation {
    pub valid: bool,
    pub overlapping_entities: Vec<EntityId>,
    pub ground_clearance_m: Option<f32>,
}

impl PhysicsWorld {
    /// Performs several closest-hit raycasts after one broad-phase refresh.
    /// Each tuple contains `(origin, direction, max_distance)` and results keep
    /// the same order as the input rays.
    pub fn raycast_closest_batch(
        &mut self,
        rays: &[(Vec3, Vec3, f32)],
        ignore: Option<EntityId>,
    ) -> Vec<Option<RaycastHit>> {
        self.refresh_queries();
        let excluded_body = ignore.and_then(|entity| self.entity_to_body.get(&entity).copied());
        rays.iter()
            .map(|(origin, direction, max_distance)| {
                if !origin.is_finite()
                    || !direction.is_finite()
                    || !max_distance.is_finite()
                    || *max_distance <= 0.0
                {
                    return None;
                }
                let direction = direction.normalize_or_zero();
                if direction.length_squared() < 1e-6 {
                    return None;
                }
                let ray = Ray::new(
                    point![origin.x, origin.y, origin.z],
                    vector![direction.x, direction.y, direction.z],
                );
                let mut filter = QueryFilter::default().exclude_sensors();
                if let Some(body) = excluded_body {
                    filter = filter.exclude_rigid_body(body);
                }
                let (handle, intersection) = self.query_pipeline.cast_ray_and_get_normal(
                    &self.rigid_body_set,
                    &self.collider_set,
                    &ray,
                    *max_distance,
                    true,
                    filter,
                )?;
                let point = ray.point_at(intersection.time_of_impact);
                Some(RaycastHit {
                    entity: self.collider_to_entity.get(&handle).copied(),
                    point: Vec3::new(point.x, point.y, point.z),
                    normal: Vec3::new(
                        intersection.normal.x,
                        intersection.normal.y,
                        intersection.normal.z,
                    ),
                    distance: intersection.time_of_impact,
                })
            })
            .collect()
    }

    /// Closest-Hit raycast that automatically refreshes the `QueryPipeline` BVH before querying.
    pub fn raycast_closest(
        &mut self,
        origin: Vec3,
        dir: Vec3,
        max_dist: f32,
        ignore: Option<EntityId>,
    ) -> Option<RaycastHit> {
        self.refresh_queries();
        let d = dir.normalize_or_zero();
        if d.length_squared() < 1e-6 {
            return None;
        }
        let ray = Ray::new(point![origin.x, origin.y, origin.z], vector![d.x, d.y, d.z]);
        let mut filter = QueryFilter::default().exclude_sensors();
        if let Some(eid) = ignore {
            if let Some(&bh) = self.entity_to_body.get(&eid) {
                filter = filter.exclude_rigid_body(bh);
            }
        }
        let (handle, inter) = self.query_pipeline.cast_ray_and_get_normal(
            &self.rigid_body_set,
            &self.collider_set,
            &ray,
            max_dist,
            true,
            filter,
        )?;
        let pt = ray.point_at(inter.time_of_impact);
        Some(RaycastHit {
            entity: self.collider_to_entity.get(&handle).copied(),
            point: Vec3::new(pt.x, pt.y, pt.z),
            normal: Vec3::new(inter.normal.x, inter.normal.y, inter.normal.z),
            distance: inter.time_of_impact,
        })
    }

    /// Fast boolean occlusion / visibility check (`Any-Hit` raycast, stops on first intersection).
    pub fn raycast_any(
        &mut self,
        origin: Vec3,
        dir: Vec3,
        max_dist: f32,
        ignore: Option<EntityId>,
    ) -> bool {
        self.refresh_queries();
        let d = dir.normalize_or_zero();
        if d.length_squared() < 1e-6 {
            return false;
        }
        let ray = Ray::new(point![origin.x, origin.y, origin.z], vector![d.x, d.y, d.z]);
        let mut filter = QueryFilter::default().exclude_sensors();
        if let Some(eid) = ignore {
            if let Some(&bh) = self.entity_to_body.get(&eid) {
                filter = filter.exclude_rigid_body(bh);
            }
        }
        self.query_pipeline
            .cast_ray(
                &self.rigid_body_set,
                &self.collider_set,
                &ray,
                max_dist,
                true,
                filter,
            )
            .is_some()
    }

    /// Multi-Hit raycast returning ALL intersections sorted by ascending distance.
    pub fn raycast_multi(
        &mut self,
        origin: Vec3,
        dir: Vec3,
        max_dist: f32,
        ignore: Option<EntityId>,
    ) -> Vec<RaycastHit> {
        self.refresh_queries();
        let d = dir.normalize_or_zero();
        if d.length_squared() < 1e-6 {
            return Vec::new();
        }
        let ray = Ray::new(point![origin.x, origin.y, origin.z], vector![d.x, d.y, d.z]);
        let mut filter = QueryFilter::default().exclude_sensors();
        if let Some(eid) = ignore {
            if let Some(&bh) = self.entity_to_body.get(&eid) {
                filter = filter.exclude_rigid_body(bh);
            }
        }
        let mut hits = Vec::new();
        self.query_pipeline.intersections_with_ray(
            &self.rigid_body_set,
            &self.collider_set,
            &ray,
            max_dist,
            true,
            filter,
            |ch, inter| {
                let pt = ray.point_at(inter.time_of_impact);
                hits.push(RaycastHit {
                    entity: self.collider_to_entity.get(&ch).copied(),
                    point: Vec3::new(pt.x, pt.y, pt.z),
                    normal: Vec3::new(inter.normal.x, inter.normal.y, inter.normal.z),
                    distance: inter.time_of_impact,
                });
                true
            },
        );
        hits.sort_by(|a, b| {
            a.distance
                .partial_cmp(&b.distance)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        hits
    }

    /// Continuous Sphere Cast (used by Camera Boom, projectiles, and narrow aperture probes).
    pub fn sphere_cast(
        &mut self,
        origin: Vec3,
        dir: Vec3,
        max_toi: f32,
        radius: f32,
        ignore: Option<EntityId>,
    ) -> Option<RaycastHit> {
        self.refresh_queries();
        let d = dir.normalize_or_zero();
        if d.length_squared() < 1e-6 {
            return None;
        }
        let shape = Ball::new(radius.max(1e-4));
        let pos = Isometry::translation(origin.x, origin.y, origin.z);
        let vel = vector![d.x, d.y, d.z];
        let mut filter = QueryFilter::default().exclude_sensors();
        if let Some(eid) = ignore {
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
                &pos,
                &vel,
                &shape,
                opts,
                filter,
            )
            .map(|(ch, hit)| RaycastHit {
                entity: self.collider_to_entity.get(&ch).copied(),
                point: Vec3::new(hit.witness1.x, hit.witness1.y, hit.witness1.z),
                normal: Vec3::new(hit.normal1.x, hit.normal1.y, hit.normal1.z),
                distance: hit.time_of_impact,
            })
    }

    /// Continuous Oriented Box Cast (for vehicles, doorways, architectural clearances & precision assemblies).
    pub fn box_cast(
        &mut self,
        origin: Vec3,
        rotation: Quat,
        half_extents: Vec3,
        dir: Vec3,
        max_toi: f32,
        ignore: Option<EntityId>,
    ) -> Option<RaycastHit> {
        self.refresh_queries();
        let d = dir.normalize_or_zero();
        if d.length_squared() < 1e-6 {
            return None;
        }
        let shape = Cuboid::new(vector![
            half_extents.x.max(1e-4),
            half_extents.y.max(1e-4),
            half_extents.z.max(1e-4),
        ]);
        let rot = rapier3d::na::UnitQuaternion::from_quaternion(rapier3d::na::Quaternion::new(
            rotation.w, rotation.x, rotation.y, rotation.z,
        ));
        let pos = Isometry::from_parts(Translation::new(origin.x, origin.y, origin.z), rot);
        let vel = vector![d.x, d.y, d.z];
        let mut filter = QueryFilter::default().exclude_sensors();
        if let Some(eid) = ignore {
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
                &pos,
                &vel,
                &shape,
                opts,
                filter,
            )
            .map(|(ch, hit)| RaycastHit {
                entity: self.collider_to_entity.get(&ch).copied(),
                point: Vec3::new(hit.witness1.x, hit.witness1.y, hit.witness1.z),
                normal: Vec3::new(hit.normal1.x, hit.normal1.y, hit.normal1.z),
                distance: hit.time_of_impact,
            })
    }

    /// Exact Oriented Box Overlap test (for placement validation & doorway/ceiling clearance checks).
    pub fn overlap_box(
        &mut self,
        center: Vec3,
        rotation: Quat,
        half_extents: Vec3,
        ignore: Option<EntityId>,
    ) -> Vec<EntityId> {
        self.refresh_queries();
        let shape = Cuboid::new(vector![
            half_extents.x.max(1e-4),
            half_extents.y.max(1e-4),
            half_extents.z.max(1e-4),
        ]);
        let rot = rapier3d::na::UnitQuaternion::from_quaternion(rapier3d::na::Quaternion::new(
            rotation.w, rotation.x, rotation.y, rotation.z,
        ));
        let pos = Isometry::from_parts(Translation::new(center.x, center.y, center.z), rot);
        let mut filter = QueryFilter::default().exclude_sensors();
        if let Some(eid) = ignore {
            if let Some(&bh) = self.entity_to_body.get(&eid) {
                filter = filter.exclude_rigid_body(bh);
            }
        }
        let mut out = Vec::new();
        self.query_pipeline.intersections_with_shape(
            &self.rigid_body_set,
            &self.collider_set,
            &pos,
            &shape,
            filter,
            |ch| {
                if let Some(&eid) = self.collider_to_entity.get(&ch) {
                    if !out.contains(&eid) {
                        out.push(eid);
                    }
                }
                true
            },
        );
        out
    }

    /// Exact Closest Point / Distance query on the nearest collider surface.
    pub fn closest_point(
        &mut self,
        pt: Vec3,
        max_dist: f32,
        ignore: Option<EntityId>,
    ) -> Option<ClosestPointHit> {
        self.refresh_queries();
        let p = point![pt.x, pt.y, pt.z];
        let mut filter = QueryFilter::default().exclude_sensors();
        if let Some(eid) = ignore {
            if let Some(&bh) = self.entity_to_body.get(&eid) {
                filter = filter.exclude_rigid_body(bh);
            }
        }
        self.query_pipeline
            .project_point_and_get_feature(&self.rigid_body_set, &self.collider_set, &p, filter)
            .and_then(|(ch, proj, _)| {
                let cp = Vec3::new(proj.point.x, proj.point.y, proj.point.z);
                let dist = pt.distance(cp);
                if dist <= max_dist {
                    Some(ClosestPointHit {
                        entity: self.collider_to_entity.get(&ch).copied(),
                        point: cp,
                        distance: dist,
                        is_inside: proj.is_inside,
                    })
                } else {
                    None
                }
            })
    }

    /// Third-person Camera Boom collision prevention using Sphere Cast + near-plane safety margin.
    pub fn resolve_camera_boom(
        &mut self,
        pivot: Vec3,
        desired_cam_pos: Vec3,
        probe_radius_m: f32,
        ignore_player: Option<EntityId>,
    ) -> CameraBoomResult {
        let delta = desired_cam_pos - pivot;
        let max_len = delta.length();
        if max_len < 1e-4 {
            return CameraBoomResult {
                resolved_pos: desired_cam_pos,
                obstructed: false,
                distance: 0.0,
            };
        }
        let dir = delta / max_len;
        if let Some(hit) =
            self.sphere_cast(pivot, dir, max_len, probe_radius_m.max(0.08), ignore_player)
        {
            let safe_d = (hit.distance - 0.05).max(0.25);
            CameraBoomResult {
                resolved_pos: pivot + dir * safe_d,
                obstructed: true,
                distance: safe_d,
            }
        } else {
            CameraBoomResult {
                resolved_pos: desired_cam_pos,
                obstructed: false,
                distance: max_len,
            }
        }
    }

    /// Validates whether an object of `half_extents` can be placed at `(pos, rot)` without intersecting
    /// existing solid geometry (respecting `PrecisionProfile::assembly_tolerance_m`).
    pub fn validate_placement(
        &mut self,
        pos: Vec3,
        rot: Quat,
        half_extents: Vec3,
        profile: &PrecisionProfile,
        ignore: Option<EntityId>,
    ) -> PlacementValidation {
        let shrink = Vec3::splat(profile.assembly_tolerance_m * 0.5);
        let test_ext = (half_extents - shrink).max(Vec3::splat(1e-4));
        let overlaps = self.overlap_box(pos, rot, test_ext, ignore);
        let ground_hit = self.raycast(pos, Vec3::NEG_Y, half_extents.y + 5.0);
        let clearance = ground_hit.map(|h| h.distance - half_extents.y);
        PlacementValidation {
            valid: overlaps.is_empty(),
            overlapping_entities: overlaps,
            ground_clearance_m: clearance,
        }
    }
}

#[cfg(test)]
mod batch_tests {
    use super::*;
    use crate::{BodyKind, ColliderShapeDesc, PhysicsWorld, RigidBodyDesc};

    #[test]
    fn raycast_batch_preserves_order_and_honors_ignored_body() {
        let mut physics = PhysicsWorld::default();
        let floor = EntityId::new_v4();
        let obstacle = EntityId::new_v4();
        physics.add_body(
            floor,
            Vec3::new(0.0, -0.1, 0.0),
            Quat::IDENTITY,
            &RigidBodyDesc {
                kind: BodyKind::Static,
                shape: ColliderShapeDesc::Box {
                    half_extents: [5.0, 0.1, 5.0],
                },
                ..Default::default()
            },
        );
        physics.add_body(
            obstacle,
            Vec3::new(2.0, 0.5, 0.0),
            Quat::IDENTITY,
            &RigidBodyDesc {
                kind: BodyKind::Static,
                shape: ColliderShapeDesc::Box {
                    half_extents: [0.4, 0.5, 0.4],
                },
                ..Default::default()
            },
        );
        let rays = [
            (Vec3::new(0.0, 2.0, 0.0), Vec3::NEG_Y, 4.0),
            (Vec3::new(2.0, 2.0, 0.0), Vec3::NEG_Y, 4.0),
            (Vec3::new(20.0, 2.0, 0.0), Vec3::NEG_Y, 4.0),
        ];
        let hits = physics.raycast_closest_batch(&rays, Some(obstacle));
        assert_eq!(hits.len(), rays.len());
        assert_eq!(hits[0].as_ref().and_then(|hit| hit.entity), Some(floor));
        assert_eq!(
            hits[1].as_ref().and_then(|hit| hit.entity),
            Some(floor),
            "the ignored vehicle body must not mask road contact"
        );
        assert!(hits[2].is_none());
    }
}
