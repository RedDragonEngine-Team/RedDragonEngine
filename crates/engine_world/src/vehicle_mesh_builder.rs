//! Universal Multi-LOD Curved Coachwork, Wheel & Interior Mesh Synthesizer (`engine_world`).
//!
//! Uses `geometry_kernel::{loft_superellipse_body, revolve_profile_x, EditableMesh, LoftStation}`
//! to build curved, beveled, multi-LOD (`LOD 0..4`) meshes from pure geometric data descriptors
//! (zero hardcoded vehicle types or trademarks).

use crate::geometry_kernel::{
    loft_superellipse_body, revolve_profile_x, EditableMesh, LoftStation,
};
use engine_core::mesh::{MeshData, Vertex};
use glam::Vec3;

#[derive(Debug, Clone)]
pub struct SubPartMeshDesc {
    pub local_offset: [f32; 3],
    pub dimensions: [f32; 3],
    pub color: [f32; 4],
    pub bevel: bool,
    pub is_wheel: bool,
    pub is_ring: bool, // steering wheel / brake disc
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
            append_mesh(&mut verts, &mut indices, &wheel_mesh, part.local_offset);
            if lod_level <= 2 {
                append_wheel_rim(
                    &mut verts,
                    &mut indices,
                    part.local_offset,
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
            append_mesh(&mut verts, &mut indices, &ring_mesh, part.local_offset);
        } else {
            let mut em = EditableMesh::unit_cube("part", Vec3::from_array(part.dimensions));
            if part.bevel && lod_level <= 1 {
                em.bevel_face(5, 0.08, 0.03);
                if lod_level == 0 {
                    em.subdivide();
                }
            }
            let mut md = em.to_runtime_mesh();
            for v in &mut md.vertices {
                v.color = part.color;
            }
            append_mesh(&mut verts, &mut indices, &md, part.local_offset);
        }
    }

    MeshData::new(name, verts, indices)
}

#[cfg(test)]
mod tests {
    use super::*;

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
            },
            SubPartMeshDesc {
                local_offset: [-0.38, 0.58, 0.1],
                dimensions: [0.54, 0.88, 0.58],
                color: [0.2, 0.2, 0.2, 1.0],
                bevel: true,
                is_wheel: false,
                is_ring: false,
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
}
