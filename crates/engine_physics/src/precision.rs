//! Geometric Precision Standard, Configurable Precision Profiles & Large World Coordinate Frame (`engine_physics::precision`).
//!
//! Explicitly separates:
//! - Unit conversions (m / cm / mm)
//! - Geometry epsilon, Contact skin, Query epsilon, Assembly tolerance, Allowed solver penetration
//! - Large World Coordinate (`DVec3`) local rebasing for sub-millimetric accuracy at >50 km from origin.

use crate::ColliderShapeDesc;
use glam::{DVec3, Quat, Vec3};
use serde::{Deserialize, Serialize};

#[inline]
pub const fn mm_to_m(mm: f32) -> f32 {
    mm * 0.001
}
#[inline]
pub const fn cm_to_m(cm: f32) -> f32 {
    cm * 0.01
}
#[inline]
pub const fn m_to_mm(m: f32) -> f32 {
    m * 1000.0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PrecisionTier {
    Standard,
    HighPrecision,
    Engineering,
    Custom,
}

/// Explicit per-category tolerances (never conflated into a single global epsilon!).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PrecisionProfile {
    pub tier: PrecisionTier,
    /// Minimum edge/vertex weld epsilon in source geometry (meters).
    pub geometry_epsilon_m: f32,
    /// Contact prediction skin thickness (meters).
    pub contact_skin_m: f32,
    /// Spatial query numerical tolerance (meters).
    pub query_epsilon_m: f32,
    /// Assembly / socket fit clearance tolerance (meters).
    pub assembly_tolerance_m: f32,
    /// Allowed steady-state solver penetration (meters).
    pub allowed_penetration_m: f32,
    /// Enable selective CCD when speed * dt > ccd_threshold_fraction * min_extent.
    pub ccd_threshold_fraction: f32,
}

impl PrecisionProfile {
    pub const fn standard() -> Self {
        Self {
            tier: PrecisionTier::Standard,
            geometry_epsilon_m: 1e-3,    // 1.0 mm
            contact_skin_m: 5e-3,        // 5.0 mm
            query_epsilon_m: 1e-4,       // 0.1 mm
            assembly_tolerance_m: 1e-2,  // 10.0 mm
            allowed_penetration_m: 5e-3, // 5.0 mm
            ccd_threshold_fraction: 0.5,
        }
    }

    pub const fn high_precision() -> Self {
        Self {
            tier: PrecisionTier::HighPrecision,
            geometry_epsilon_m: 5e-4,    // 0.5 mm
            contact_skin_m: 2e-3,        // 2.0 mm
            query_epsilon_m: 5e-5,       // 0.05 mm
            assembly_tolerance_m: 2e-3,  // 2.0 mm
            allowed_penetration_m: 2e-3, // 2.0 mm
            ccd_threshold_fraction: 0.35,
        }
    }

    pub const fn engineering() -> Self {
        Self {
            tier: PrecisionTier::Engineering,
            geometry_epsilon_m: 1e-4,    // 0.1 mm
            contact_skin_m: 2e-4,        // 0.2 mm
            query_epsilon_m: 1e-5,       // 0.01 mm
            assembly_tolerance_m: 5e-4,  // 0.5 mm
            allowed_penetration_m: 5e-4, // 0.5 mm
            ccd_threshold_fraction: 0.2,
        }
    }

    /// Returns `true` if a body moving at `speed_m_s` with smallest half-extent `min_half_extent_m`
    /// requires Continuous Collision Detection at `dt` to prevent tunneling.
    pub fn should_enable_ccd(&self, speed_m_s: f32, min_half_extent_m: f32, dt: f32) -> bool {
        let travel = speed_m_s.abs() * dt.max(0.0);
        travel > (min_half_extent_m.max(1e-4) * 2.0) * self.ccd_threshold_fraction
    }
}

impl Default for PrecisionProfile {
    fn default() -> Self {
        Self::standard()
    }
}

/// Large World Coordinate (`f64`) local rebase frame: keeps Rapier3D `f32` physics coordinates
/// centered near `(0, 0, 0)` so sub-millimetric precision is preserved even at >50 km from origin!
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct LocalCoordinateFrame {
    pub origin_world: DVec3,
    pub rebase_threshold_m: f64,
}

impl Default for LocalCoordinateFrame {
    fn default() -> Self {
        Self {
            origin_world: DVec3::ZERO,
            rebase_threshold_m: 512.0,
        }
    }
}

impl LocalCoordinateFrame {
    pub fn new(origin_world: DVec3) -> Self {
        Self {
            origin_world,
            rebase_threshold_m: 512.0,
        }
    }

    #[inline]
    pub fn world_to_local(&self, world_pos: DVec3) -> Vec3 {
        (world_pos - self.origin_world).as_vec3()
    }

    #[inline]
    pub fn local_to_world(&self, local_pos: Vec3) -> DVec3 {
        self.origin_world + local_pos.as_dvec3()
    }

    /// Re-centers the frame if `focus_world` exceeds `rebase_threshold_m`, returning the `Vec3` shift delta.
    pub fn rebase_if_needed(&mut self, focus_world: DVec3) -> Option<Vec3> {
        let offset = focus_world - self.origin_world;
        if offset.length() >= self.rebase_threshold_m {
            let delta = offset.as_vec3();
            self.origin_world = focus_world;
            Some(delta)
        } else {
            None
        }
    }
}

/// Explicitly validates and applies non-uniform scale to primitive collider shapes without invalid math.
pub fn scale_collider_shape(shape: &ColliderShapeDesc, scale: Vec3) -> ColliderShapeDesc {
    let sx = scale.x.abs().max(1e-4);
    let sy = scale.y.abs().max(1e-4);
    let sz = scale.z.abs().max(1e-4);
    match *shape {
        ColliderShapeDesc::Box {
            half_extents: [hx, hy, hz],
        } => ColliderShapeDesc::Box {
            half_extents: [hx * sx, hy * sy, hz * sz],
        },
        ColliderShapeDesc::Sphere { radius } => {
            // Non-uniform sphere safely projects to bounding radius or box if strongly anisotropic
            let max_s = sx.max(sy).max(sz);
            let min_s = sx.min(sy).min(sz);
            if max_s / min_s > 1.25 {
                ColliderShapeDesc::Box {
                    half_extents: [radius * sx, radius * sy, radius * sz],
                }
            } else {
                ColliderShapeDesc::Sphere {
                    radius: radius * max_s,
                }
            }
        }
        ColliderShapeDesc::CapsuleY {
            half_height,
            radius,
        } => ColliderShapeDesc::CapsuleY {
            half_height: half_height * sy,
            radius: radius * sx.max(sz),
        },
        ColliderShapeDesc::CylinderY {
            half_height,
            radius,
        } => ColliderShapeDesc::CylinderY {
            half_height: half_height * sy,
            radius: radius * sx.max(sz),
        },
        ColliderShapeDesc::ConeY {
            half_height,
            radius,
        } => ColliderShapeDesc::ConeY {
            half_height: half_height * sy,
            radius: radius * sx.max(sz),
        },
    }
}

/// Evaluates whether a contact on a one-way platform (normal `platform_up`) should block a body moving at `body_vel`.
pub fn evaluate_one_way_contact(
    platform_up: Vec3,
    body_vel: Vec3,
    body_bottom_y: f32,
    platform_top_y: f32,
    tol_m: f32,
) -> bool {
    let up = platform_up.normalize_or_zero();
    let descending = body_vel.dot(up) <= 0.01;
    let above_surface = body_bottom_y >= platform_top_y - tol_m.max(1e-4);
    descending && above_surface
}

/// Checks socket alignment within an explicit millimetric `PrecisionProfile::assembly_tolerance_m`.
#[derive(Debug, Clone, Copy)]
pub struct AssemblyAlignmentReport {
    pub position_error_m: f32,
    pub angular_error_deg: f32,
    pub within_tolerance: bool,
}

pub fn check_socket_alignment(
    pos_a: Vec3,
    rot_a: Quat,
    pos_b: Vec3,
    rot_b: Quat,
    profile: &PrecisionProfile,
    max_angle_deg: f32,
) -> AssemblyAlignmentReport {
    let pos_err = pos_a.distance(pos_b);
    let ang_err = rot_a.angle_between(rot_b).to_degrees();
    AssemblyAlignmentReport {
        position_error_m: pos_err,
        angular_error_deg: ang_err,
        within_tolerance: pos_err <= profile.assembly_tolerance_m && ang_err <= max_angle_deg,
    }
}
