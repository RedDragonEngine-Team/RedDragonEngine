//! Universal Multi-LOD Curved Coachwork, Wheel & Interior Mesh Synthesizer (`engine_world`).
//!
//! Uses `geometry_kernel::{loft_superellipse_body, revolve_profile_x, EditableMesh, LoftStation}`
//! to build curved, beveled, multi-LOD (`LOD 0..4`) meshes from pure geometric data descriptors
//! (zero hardcoded vehicle types or trademarks).

use crate::geometry_kernel::{
    loft_superellipse_body, revolve_profile_x, EditableMesh, LoftStation,
};
use engine_core::mesh::{MeshData, Vertex};
use glam::{Quat, Vec3};

#[derive(Debug, Clone)]
pub struct SubPartMeshDesc {
    pub local_offset: [f32; 3],
    pub dimensions: [f32; 3],
    pub color: [f32; 4],
    pub bevel: bool,
    pub is_wheel: bool,
    pub is_ring: bool, // steering wheel / brake disc
    pub shape: SubPartShape,
    pub articulation: Option<SubPartArticulation>,
}

#[derive(Debug, Clone, Copy)]
pub struct SubPartArticulation {
    pub axis: [f32; 3],
    /// Hinge location in the part's local coordinates, relative to its center.
    pub pivot: [f32; 3],
    pub angle_deg: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubPartShape {
    Box,
    Seat,
    HandrailFrame,
    SteeringWheel,
    WindowFrame,
}

fn append_mesh(
    dst_verts: &mut Vec<Vertex>,
    dst_idx: &mut Vec<u32>,
    src: &MeshData,
    offset: [f32; 3],
) {
    let base = dst_verts.len() as u32;
    for v in &src.vertices {
        let mut nv = *v;
        nv.position[0] += offset[0];
        nv.position[1] += offset[1];
        nv.position[2] += offset[2];
        dst_verts.push(nv);
    }
    for &i in &src.indices {
        dst_idx.push(base + i);
    }
}

fn append_colored_box(
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    center: [f32; 3],
    dimensions: [f32; 3],
    color: [f32; 4],
    bevel: bool,
    lod_level: u8,
) {
    let mut em = EditableMesh::unit_cube("part", Vec3::from_array(dimensions));
    if bevel && lod_level <= 1 {
        em.bevel_face(5, 0.08, 0.03);
        if lod_level == 0 {
            em.subdivide();
        }
    }
    let mut md = em.to_runtime_mesh();
    for v in &mut md.vertices {
        v.color = color;
    }
    append_mesh(verts, indices, &md, center);
}

fn append_tube_between(
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    start: Vec3,
    end: Vec3,
    radius: f32,
    radial_segments: usize,
    color: [f32; 4],
) {
    let axis = (end - start).normalize_or_zero();
    if axis.length_squared() < 0.5 || !radius.is_finite() || radius <= 0.0 {
        return;
    }
    let reference = if axis.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
    let tangent = axis.cross(reference).normalize_or_zero();
    let bitangent = axis.cross(tangent).normalize_or_zero();
    let segments = radial_segments.clamp(5, 12);
    let base = verts.len() as u32;
    for (ring, point) in [start, end].into_iter().enumerate() {
        for i in 0..segments {
            let angle = std::f32::consts::TAU * i as f32 / segments as f32;
            let normal = tangent * angle.cos() + bitangent * angle.sin();
            verts.push(Vertex {
                position: (point + normal * radius).to_array(),
                normal: normal.to_array(),
                uv: [i as f32 / segments as f32, ring as f32],
                color,
            });
        }
    }
    for i in 0..segments as u32 {
        let next = (i + 1) % segments as u32;
        let a = base + i;
        let b = base + next;
        let c = base + segments as u32 + i;
        let d = base + segments as u32 + next;
        indices.extend_from_slice(&[a, b, c, b, d, c]);
    }
}

fn append_handrail_frame(
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    center: [f32; 3],
    dimensions: [f32; 3],
    color: [f32; 4],
    lod_level: u8,
) {
    let center = Vec3::from_array(center);
    let [width, height, length] = dimensions.map(|v| v.max(0.1));
    let side_x = width * 0.42;
    let low_y = -height * 0.40;
    let high_y = height * 0.38;
    let z0 = -length * 0.46;
    let z1 = length * 0.46;
    let radius = (width.min(height) * 0.018).clamp(0.012, 0.045);
    let segments = if lod_level == 0 { 10 } else { 7 };
    for side in [-side_x, side_x] {
        for y in [height * 0.10, high_y] {
            append_tube_between(
                verts,
                indices,
                center + Vec3::new(side, y, z0),
                center + Vec3::new(side, y, z1),
                radius,
                segments,
                color,
            );
        }
        let post_count = (length / 1.25).ceil().clamp(2.0, 12.0) as usize;
        for post in 0..=post_count {
            let t = post as f32 / post_count as f32;
            let z = z0 + (z1 - z0) * t;
            append_tube_between(
                verts,
                indices,
                center + Vec3::new(side, low_y, z),
                center + Vec3::new(side, high_y, z),
                radius,
                segments,
                color,
            );
        }
    }
}

fn append_seat_mesh(
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    center: [f32; 3],
    dimensions: [f32; 3],
    color: [f32; 4],
    lod_level: u8,
) {
    let [width, height, depth] = dimensions.map(|v| v.max(0.08));
    append_colored_box(
        verts,
        indices,
        [
            center[0],
            center[1] - height * 0.30,
            center[2] + depth * 0.08,
        ],
        [width, height * 0.22, depth],
        color,
        true,
        lod_level,
    );
    append_colored_box(
        verts,
        indices,
        [
            center[0],
            center[1] + height * 0.06,
            center[2] - depth * 0.38,
        ],
        [width, height * 0.68, depth * 0.22],
        color,
        true,
        lod_level,
    );
}

/// Z-facing tilted 3-spoke sport steering wheel so cockpit views look directly at the round
/// wheel rim, brushed silver Y-spokes, and center hub (instead of X-revolved wheel profiles).
fn append_steering_wheel_mesh(
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    center: [f32; 3],
    dimensions: [f32; 3],
    rim_color: [f32; 4],
    lod_level: u8,
) {
    let radius = (dimensions[0].max(dimensions[1]) * 0.48).max(0.08);
    let tube_r = (radius * 0.12).clamp(0.012, 0.028);
    let segs = if lod_level == 0 {
        28
    } else if lod_level == 1 {
        20
    } else {
        12
    };
    let tilt = Quat::from_rotation_x(-0.32);
    let c = Vec3::from_array(center);
    let silver = [0.84, 0.87, 0.92, 1.0];
    let hub_dark = [0.13, 0.14, 0.17, 1.0];
    let badge_blue = [0.08, 0.72, 1.0, 1.0];

    for i in 0..segs {
        let a0 = std::f32::consts::TAU * i as f32 / segs as f32;
        let a1 = std::f32::consts::TAU * (i + 1) as f32 / segs as f32;
        let p0 = c + tilt * Vec3::new(a0.cos() * radius, a0.sin() * radius, 0.0);
        let p1 = c + tilt * Vec3::new(a1.cos() * radius, a1.sin() * radius, 0.0);
        append_tube_between(verts, indices, p0, p1, tube_r, 8, rim_color);
    }
    for spoke_end in [
        Vec3::new(-radius * 0.92, -0.01, 0.0),
        Vec3::new(radius * 0.92, -0.01, 0.0),
        Vec3::new(0.0, -radius * 0.92, 0.0),
    ] {
        append_tube_between(
            verts,
            indices,
            c + tilt * (spoke_end * 0.18),
            c + tilt * spoke_end,
            tube_r * 0.62,
            6,
            silver,
        );
    }
    append_colored_box(
        verts,
        indices,
        center,
        [radius * 0.56, radius * 0.48, tube_r * 1.9],
        hub_dark,
        true,
        lod_level,
    );
    let badge_c = c + tilt * Vec3::new(0.0, 0.0, -tube_r * 1.05);
    append_colored_box(
        verts,
        indices,
        badge_c.to_array(),
        [radius * 0.24, radius * 0.24, 0.008],
        badge_blue,
        false,
        lod_level,
    );
}

/// Perimeter rubber/chrome window frame leaving the center 100% open & transparent
/// so opaque vehicle materials never turn windshields into solid walls!
fn append_window_frame_mesh(
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    center: [f32; 3],
    dimensions: [f32; 3],
    lod_level: u8,
) {
    let [w, h, d] = dimensions.map(|v| v.max(0.012));
    let border = 0.032_f32.min(w * 0.12).min(h * 0.12);
    let seal = [0.10, 0.11, 0.14, 1.0];
    append_colored_box(
        verts,
        indices,
        [center[0], center[1] + (h - border) * 0.5, center[2]],
        [w, border, d.max(0.024)],
        seal,
        false,
        lod_level,
    );
    append_colored_box(
        verts,
        indices,
        [center[0], center[1] - (h - border) * 0.5, center[2]],
        [w, border, d.max(0.024)],
        seal,
        false,
        lod_level,
    );
    append_colored_box(
        verts,
        indices,
        [center[0] - (w - border) * 0.5, center[1], center[2]],
        [border, h, d.max(0.024)],
        seal,
        false,
        lod_level,
    );
    append_colored_box(
        verts,
        indices,
        [center[0] + (w - border) * 0.5, center[1], center[2]],
        [border, h, d.max(0.024)],
        seal,
        false,
        lod_level,
    );
}

/// Adds a lightweight alloy rim, hub and five spokes to a tire mesh. The wheel
/// axis is local X; both faces are generated so left/right wheels read correctly.
fn append_wheel_rim(
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    center: [f32; 3],
    tire_radius: f32,
    half_width: f32,
    segments: usize,
) {
    let segments = segments.clamp(8, 24);
    let outer_r = tire_radius * 0.70;
    let inner_r = tire_radius * 0.43;
    let hub_r = tire_radius * 0.27;
    let silver = [0.56, 0.60, 0.65, 1.0];
    let graphite = [0.20, 0.23, 0.27, 1.0];

    for side in [-1.0f32, 1.0] {
        let x = center[0] + side * half_width * 0.86;
        let base = verts.len() as u32;
        for radius in [outer_r, inner_r] {
            for i in 0..segments {
                let angle = std::f32::consts::TAU * i as f32 / segments as f32;
                verts.push(Vertex {
                    position: [
                        x,
                        center[1] + radius * angle.cos(),
                        center[2] + radius * angle.sin(),
                    ],
                    normal: [side, 0.0, 0.0],
                    uv: [i as f32 / segments as f32, radius / tire_radius],
                    color: silver,
                });
            }
        }
        for i in 0..segments as u32 {
            let next = (i + 1) % segments as u32;
            let a = base + i;
            let b = base + next;
            let c = base + segments as u32 + i;
            let d = base + segments as u32 + next;
            if side > 0.0 {
                indices.extend_from_slice(&[a, b, c, b, d, c]);
            } else {
                indices.extend_from_slice(&[a, c, b, b, c, d]);
            }
        }

        // Five broad spokes connect the hub to the inner rim; each is a small
        // tapered quad in the wheel face and keeps the lower LODs inexpensive.
        for spoke in 0..5 {
            let angle = std::f32::consts::TAU * spoke as f32 / 5.0;
            let half_angle = 0.075f32;
            let spoke_base = verts.len() as u32;
            for (radius, offset) in [
                (hub_r, -half_angle),
                (hub_r, half_angle),
                (inner_r * 0.94, half_angle * 0.55),
                (inner_r * 0.94, -half_angle * 0.55),
            ] {
                let a = angle + offset;
                verts.push(Vertex {
                    position: [
                        x,
                        center[1] + radius * a.cos(),
                        center[2] + radius * a.sin(),
                    ],
                    normal: [side, 0.0, 0.0],
                    uv: [radius / tire_radius, a / std::f32::consts::TAU],
                    color: silver,
                });
            }
            if side > 0.0 {
                indices.extend_from_slice(&[
                    spoke_base,
                    spoke_base + 1,
                    spoke_base + 2,
                    spoke_base,
                    spoke_base + 2,
                    spoke_base + 3,
                ]);
            } else {
                indices.extend_from_slice(&[
                    spoke_base,
                    spoke_base + 2,
                    spoke_base + 1,
                    spoke_base,
                    spoke_base + 3,
                    spoke_base + 2,
                ]);
            }
        }

        // A dark capped hub gives the wheel a readable center even at medium LOD.
        let hub_base = verts.len() as u32;
        verts.push(Vertex {
            position: [x, center[1], center[2]],
            normal: [side, 0.0, 0.0],
            uv: [0.5, 0.5],
            color: graphite,
        });
        for i in 0..segments as u32 {
            let angle = std::f32::consts::TAU * i as f32 / segments as f32;
            verts.push(Vertex {
                position: [
                    x,
                    center[1] + hub_r * angle.cos(),
                    center[2] + hub_r * angle.sin(),
                ],
                normal: [side, 0.0, 0.0],
                uv: [0.5 + 0.5 * angle.cos(), 0.5 + 0.5 * angle.sin()],
                color: graphite,
            });
        }
        for i in 0..segments as u32 {
            let next = (i + 1) % segments as u32;
            if side > 0.0 {
                indices.extend_from_slice(&[hub_base, hub_base + 1 + i, hub_base + 1 + next]);
            } else {
                indices.extend_from_slice(&[hub_base, hub_base + 1 + next, hub_base + 1 + i]);
            }
        }
    }
}

/// Builds a multi-part curved + beveled vehicle `MeshData` at the requested `lod_level` (`0` = high-poly .. `4` = coarse).
/// When `hide_coachwork_xray` is true, omits the outer lofted shell to expose chassis, powertrain, and full cockpit interior.
pub fn synthesize_curved_assembly_mesh(
    name: impl Into<String>,
    coachwork: &[LoftStation],
    body_color: [f32; 4],
    subparts: &[SubPartMeshDesc],
    lod_level: u8,
    hide_coachwork_xray: bool,
) -> MeshData {
    let ring_segs = match lod_level {
        0 => 40,
        1 => 26,
        2 => 16,
        3 => 10,
        _ => 8,
    };
    let wheel_segs = match lod_level {
        0 => 36,
        1 => 24,
        2 => 16,
        _ => 10,
    };

    let mut verts = Vec::new();
    let mut indices = Vec::new();

    if !hide_coachwork_xray && coachwork.len() >= 2 {
        let body = loft_superellipse_body("coachwork", coachwork, ring_segs, body_color);
        append_mesh(&mut verts, &mut indices, &body, [0.0, 0.0, 0.0]);
    }

    for part in subparts {
        let mut part_verts = Vec::new();
        let mut part_indices = Vec::new();
        if part.is_wheel {
            let r = (part.dimensions[1] * 0.5).max(0.05);
            let hw = (part.dimensions[0] * 0.5).max(0.02);
            // Multi-contour tire + shoulder bevel + alloy rim dish profile
            let profile = [
                (r * 0.35, -hw * 0.85),
                (r * 0.68, -hw * 0.92),
                (r * 0.94, -hw),
                (r, -hw * 0.72),
                (r, hw * 0.72),
                (r * 0.94, hw),
                (r * 0.68, hw * 0.92),
                (r * 0.35, hw * 0.85),
            ];
            let wheel_mesh = revolve_profile_x("wheel", &profile, wheel_segs, [0.0; 3], part.color);
            append_mesh(&mut part_verts, &mut part_indices, &wheel_mesh, [0.0; 3]);
            if lod_level <= 2 {
                append_wheel_rim(
                    &mut part_verts,
                    &mut part_indices,
                    [0.0; 3],
                    r,
                    hw,
                    wheel_segs / 2,
                );
            }
        } else if part.is_ring {
            let r = (part.dimensions[0] * 0.5).max(0.04);
            let ht = (part.dimensions[2] * 0.5).max(0.01);
            let profile = [
                (r * 0.78, -ht),
                (r, -ht * 0.5),
                (r, ht * 0.5),
                (r * 0.78, ht),
            ];
            let ring_mesh =
                revolve_profile_x("ring", &profile, wheel_segs.max(12), [0.0; 3], part.color);
            append_mesh(&mut part_verts, &mut part_indices, &ring_mesh, [0.0; 3]);
        } else {
            match part.shape {
                SubPartShape::Box => append_colored_box(
                    &mut part_verts,
                    &mut part_indices,
                    [0.0; 3],
                    part.dimensions,
                    part.color,
                    part.bevel,
                    lod_level,
                ),
                SubPartShape::Seat => append_seat_mesh(
                    &mut part_verts,
                    &mut part_indices,
                    [0.0; 3],
                    part.dimensions,
                    part.color,
                    lod_level,
                ),
                SubPartShape::HandrailFrame => append_handrail_frame(
                    &mut part_verts,
                    &mut part_indices,
                    [0.0; 3],
                    part.dimensions,
                    part.color,
                    lod_level,
                ),
                SubPartShape::SteeringWheel => append_steering_wheel_mesh(
                    &mut part_verts,
                    &mut part_indices,
                    [0.0; 3],
                    part.dimensions,
                    part.color,
                    lod_level,
                ),
                SubPartShape::WindowFrame => append_window_frame_mesh(
                    &mut part_verts,
                    &mut part_indices,
                    [0.0; 3],
                    part.dimensions,
                    lod_level,
                ),
            }
        }

        let base = verts.len() as u32;
        let transform = part.articulation.and_then(|art| {
            let axis = Vec3::from_array(art.axis).normalize_or_zero();
            (axis.length_squared() > 0.5 && art.angle_deg.is_finite()).then(|| {
                (
                    Quat::from_axis_angle(axis, art.angle_deg.to_radians()),
                    Vec3::from_array(art.pivot),
                )
            })
        });
        for mut vertex in part_verts {
            let local = Vec3::from_array(vertex.position);
            let position = if let Some((rotation, pivot)) = transform {
                pivot + rotation * (local - pivot)
            } else {
                local
            };
            vertex.position = (position + Vec3::from_array(part.local_offset)).to_array();
            if let Some((rotation, _)) = transform {
                vertex.normal = (rotation * Vec3::from_array(vertex.normal))
                    .normalize_or_zero()
                    .to_array();
            }
            verts.push(vertex);
        }
        indices.extend(part_indices.into_iter().map(|index| base + index));
    }

    MeshData::new(name, verts, indices)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn articulated_part_rotates_around_its_local_hinge_pivot() {
        let part = SubPartMeshDesc {
            local_offset: [2.0, 0.0, 0.0],
            dimensions: [2.0, 1.0, 0.2],
            color: [1.0; 4],
            bevel: false,
            is_wheel: false,
            is_ring: false,
            shape: SubPartShape::Box,
            articulation: Some(SubPartArticulation {
                axis: [0.0, 1.0, 0.0],
                pivot: [-1.0, 0.0, 0.0],
                angle_deg: 90.0,
            }),
        };
        let mesh = synthesize_curved_assembly_mesh("hinged", &[], [0.0; 4], &[part], 4, true);
        let min = mesh
            .vertices
            .iter()
            .fold(Vec3::splat(f32::INFINITY), |acc, v| {
                acc.min(Vec3::from_array(v.position))
            });
        let max = mesh
            .vertices
            .iter()
            .fold(Vec3::splat(f32::NEG_INFINITY), |acc, v| {
                acc.max(Vec3::from_array(v.position))
            });
        let center = (min + max) * 0.5;
        assert!(
            (center.x - 1.0).abs() < 1e-4,
            "rotated box center x: {center:?}"
        );
        assert!(
            (center.z + 1.0).abs() < 1e-4,
            "rotated box center z: {center:?}"
        );
    }

    #[test]
    fn test_multi_lod_curved_assembly_synthesis_and_xray() {
        let stations = vec![
            LoftStation {
                z: -2.0,
                center_y: 0.6,
                half_width: 0.85,
                half_height: 0.3,
                superellipse_power: 3.5,
            },
            LoftStation {
                z: 0.0,
                center_y: 0.9,
                half_width: 0.90,
                half_height: 0.5,
                superellipse_power: 3.5,
            },
            LoftStation {
                z: 2.0,
                center_y: 0.6,
                half_width: 0.82,
                half_height: 0.25,
                superellipse_power: 3.5,
            },
        ];
        let parts = vec![
            SubPartMeshDesc {
                local_offset: [-0.8, 0.34, 1.3],
                dimensions: [0.22, 0.68, 0.68],
                color: [0.1, 0.1, 0.1, 1.0],
                bevel: false,
                is_wheel: true,
                is_ring: false,
                shape: SubPartShape::Box,
                articulation: None,
            },
            SubPartMeshDesc {
                local_offset: [-0.38, 0.58, 0.1],
                dimensions: [0.54, 0.88, 0.58],
                color: [0.2, 0.2, 0.2, 1.0],
                bevel: true,
                is_wheel: false,
                is_ring: false,
                shape: SubPartShape::Box,
                articulation: None,
            },
        ];

        let lod0 = synthesize_curved_assembly_mesh(
            "v_lod0",
            &stations,
            [0.8, 0.1, 0.1, 1.0],
            &parts,
            0,
            false,
        );
        let lod3 = synthesize_curved_assembly_mesh(
            "v_lod3",
            &stations,
            [0.8, 0.1, 0.1, 1.0],
            &parts,
            3,
            false,
        );
        let xray = synthesize_curved_assembly_mesh(
            "v_xray",
            &stations,
            [0.8, 0.1, 0.1, 1.0],
            &parts,
            0,
            true,
        );

        assert!(
            lod0.indices.len() > lod3.indices.len() * 2,
            "LOD 0 must have significantly higher detail than LOD 3"
        );
        assert!(
            xray.indices.len() < lod0.indices.len(),
            "X-Ray must omit exterior coachwork shell"
        );
        assert!(
            lod0.vertices
                .iter()
                .any(|v| v.color[0] > 0.5 && v.color[2] > 0.5),
            "close wheel LOD should include the alloy rim material"
        );
        let lod2 = synthesize_curved_assembly_mesh(
            "v_lod2",
            &stations,
            [0.8, 0.1, 0.1, 1.0],
            &parts,
            2,
            false,
        );
        let lod3 = synthesize_curved_assembly_mesh(
            "v_lod3",
            &stations,
            [0.8, 0.1, 0.1, 1.0],
            &parts,
            3,
            false,
        );
        assert!(
            lod2.indices.len() > lod3.indices.len(),
            "rim detail should be removed at distant LODs"
        );
    }

    #[test]
    fn handrails_and_seats_generate_usable_interior_geometry() {
        let frame = synthesize_curved_assembly_mesh(
            "bus_handrail",
            &[],
            [0.2, 0.2, 0.2, 1.0],
            &[SubPartMeshDesc {
                local_offset: [0.0, 1.65, 0.0],
                dimensions: [1.65, 2.1, 9.2],
                color: [0.68, 0.70, 0.73, 1.0],
                bevel: false,
                is_wheel: false,
                is_ring: false,
                shape: SubPartShape::HandrailFrame,
                articulation: None,
            }],
            1,
            false,
        );
        assert!(
            frame.indices.len() > 900,
            "handrail should be a multi-bar frame, not one block"
        );
        let min_x = frame
            .vertices
            .iter()
            .map(|v| v.position[0])
            .fold(f32::INFINITY, f32::min);
        let max_x = frame
            .vertices
            .iter()
            .map(|v| v.position[0])
            .fold(f32::NEG_INFINITY, f32::max);
        assert!(
            max_x - min_x < 1.6,
            "frame posts must leave the cabin center open"
        );

        let seat = synthesize_curved_assembly_mesh(
            "bus_seat",
            &[],
            [0.2, 0.2, 0.2, 1.0],
            &[SubPartMeshDesc {
                local_offset: [0.88, 0.95, 2.4],
                dimensions: [0.48, 0.64, 0.44],
                color: [0.16, 0.20, 0.25, 1.0],
                bevel: true,
                is_wheel: false,
                is_ring: false,
                shape: SubPartShape::Seat,
                articulation: None,
            }],
            0,
            false,
        );
        assert!(
            seat.indices.len() > 36,
            "seat should have separate cushion and backrest meshes"
        );
    }
}
