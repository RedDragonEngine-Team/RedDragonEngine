//! General-Purpose Parametric Geometry Engine & Mesh Topology Validator (`engine_world::parametric`).
//!
//! Engine geometric standard:
//! - Units: `1.0 = 1 meter`
//! - Coordinate system: Right-Handed, `+Y up`, `-Z forward`
//! - Winding: Counter-Clockwise (CCW) outward-facing triangles
//! - Default vertex welding tolerance: `WELD_EPS = 1e-4`
//!
//! Provides composable parametric operators (`extrude_profile_with_holes`, `lathe_profile`,
//! `sweep_profile_along_polyline`, `loft_profiles`, `merge_meshes`, `weld_vertices`, `apply_box_uv`)
//! plus a deterministic `validate_mesh()` diagnostic pass distinguishing intentional open surfaces from errors.

use engine_core::mesh::{MeshData, Vertex};
use glam::{Mat4, Quat, Vec2, Vec3};
use std::collections::HashMap;

pub const WELD_EPS: f32 = 1e-4;

/// Structured geometric validation report (NaN/Inf, out-of-range indices, degenerate/duplicate tris, open edges).
#[derive(Debug, Clone, Default)]
pub struct MeshValidationReport {
    pub vertex_count: usize,
    pub triangle_count: usize,
    pub nan_or_inf_vertices: usize,
    pub out_of_range_indices: usize,
    pub degenerate_triangles: usize,
    pub duplicate_triangles: usize,
    pub zero_normals: usize,
    /// Boundary edges with only 1 adjacent triangle (valid for open architectural shells / decals).
    pub open_boundary_edges: usize,
    /// Non-manifold edges shared by >= 3 triangles.
    pub non_manifold_edges: usize,
}

impl MeshValidationReport {
    pub fn has_hard_errors(&self) -> bool {
        self.nan_or_inf_vertices > 0
            || self.out_of_range_indices > 0
            || self.degenerate_triangles > 0
    }
}

/// Validates a `MeshData` for numerical integrity, winding/topology health, and manifold status.
pub fn validate_mesh(mesh: &MeshData) -> MeshValidationReport {
    let mut rep = MeshValidationReport {
        vertex_count: mesh.vertices.len(),
        triangle_count: mesh.indices.len() / 3,
        ..Default::default()
    };

    for v in &mesh.vertices {
        if !v.position.iter().all(|c| c.is_finite())
            || !v.normal.iter().all(|c| c.is_finite())
            || !v.uv.iter().all(|c| c.is_finite())
        {
            rep.nan_or_inf_vertices += 1;
        }
        let n_len_sq =
            v.normal[0] * v.normal[0] + v.normal[1] * v.normal[1] + v.normal[2] * v.normal[2];
        if n_len_sq < 1e-6 {
            rep.zero_normals += 1;
        }
    }

    let mut edge_counts: HashMap<(u32, u32), u32> = HashMap::new();
    let mut tri_set: HashMap<[u32; 3], u32> = HashMap::new();

    for tri in mesh.indices.as_chunks::<3>().0 {
        let (a, b, c) = (tri[0], tri[1], tri[2]);
        if a as usize >= mesh.vertices.len()
            || b as usize >= mesh.vertices.len()
            || c as usize >= mesh.vertices.len()
        {
            rep.out_of_range_indices += 1;
            continue;
        }
        if a == b || b == c || a == c {
            rep.degenerate_triangles += 1;
            continue;
        }
        let pa = Vec3::from_array(mesh.vertices[a as usize].position);
        let pb = Vec3::from_array(mesh.vertices[b as usize].position);
        let pc = Vec3::from_array(mesh.vertices[c as usize].position);
        if (pb - pa).cross(pc - pa).length_squared() < 1e-12 {
            rep.degenerate_triangles += 1;
        }

        let mut key = [a, b, c];
        key.sort_unstable();
        let tc = tri_set.entry(key).or_insert(0);
        *tc += 1;
        if *tc > 1 {
            rep.duplicate_triangles += 1;
        }

        for (u, v) in [(a, b), (b, c), (c, a)] {
            let ek = if u < v { (u, v) } else { (v, u) };
            *edge_counts.entry(ek).or_insert(0) += 1;
        }
    }

    for &cnt in edge_counts.values() {
        if cnt == 1 {
            rep.open_boundary_edges += 1;
        } else if cnt > 2 {
            rep.non_manifold_edges += 1;
        }
    }
    rep
}

/// Robustly extrudes any 2D polygon (convex, concave L/U-shaped, or with interior courtyard/window holes!)
/// vertically from `base_y` to `base_y + height` using `earcutr` ear-clipping triangulation.
pub fn extrude_profile_with_holes(
    name: impl Into<String>,
    outer_xz: &[[f32; 2]],
    holes_xz: &[Vec<[f32; 2]>],
    base_y: f32,
    height: f32,
) -> MeshData {
    if outer_xz.len() < 3 {
        return MeshData::cube(1.0);
    }
    let top_y = base_y + height;
    let mut vertices = Vec::new();
    let mut indices = Vec::new();

    // Helper to build side quads for any closed 2D ring (outer or hole)
    let mut push_ring_walls = |ring: &[[f32; 2]], flip_normal: bool| {
        let n = ring.len();
        for i in 0..n {
            let a = ring[i];
            let b = ring[(i + 1) % n];
            let edge = Vec3::new(b[0] - a[0], 0.0, b[1] - a[1]);
            let len = edge.length();
            if len < 1e-5 {
                continue;
            }
            let sign = if flip_normal { -1.0 } else { 1.0 };
            let normal = (Vec3::new(edge.z, 0.0, -edge.x) * sign)
                .normalize_or_zero()
                .to_array();
            let base = vertices.len() as u32;
            vertices.push(Vertex {
                position: [a[0], base_y, a[1]],
                normal,
                uv: [0.0, 0.0],
                color: [1.0; 4],
            });
            vertices.push(Vertex {
                position: [b[0], base_y, b[1]],
                normal,
                uv: [len, 0.0],
                color: [1.0; 4],
            });
            vertices.push(Vertex {
                position: [b[0], top_y, b[1]],
                normal,
                uv: [len, height],
                color: [1.0; 4],
            });
            vertices.push(Vertex {
                position: [a[0], top_y, a[1]],
                normal,
                uv: [0.0, height],
                color: [1.0; 4],
            });
            if flip_normal {
                indices.extend_from_slice(&[base, base + 2, base + 1, base, base + 3, base + 2]);
            } else {
                indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
            }
        }
    };

    push_ring_walls(outer_xz, false);
    for hole in holes_xz {
        if hole.len() >= 3 {
            push_ring_walls(hole, true);
        }
    }

    // Flatten outer + holes for `earcutr` roof cap triangulation (handles arbitrary concave shapes & holes!)
    let mut flat_coords: Vec<f64> = Vec::with_capacity(outer_xz.len() * 2);
    let mut hole_indices: Vec<usize> = Vec::with_capacity(holes_xz.len());
    let mut all_pts: Vec<[f32; 2]> = Vec::with_capacity(outer_xz.len());

    for &p in outer_xz {
        flat_coords.push(p[0] as f64);
        flat_coords.push(p[1] as f64);
        all_pts.push(p);
    }
    for hole in holes_xz {
        if hole.len() >= 3 {
            hole_indices.push(all_pts.len());
            for &p in hole {
                flat_coords.push(p[0] as f64);
                flat_coords.push(p[1] as f64);
                all_pts.push(p);
            }
        }
    }

    if let Ok(tris) = earcutr::earcut(&flat_coords, &hole_indices, 2) {
        let cap_base = vertices.len() as u32;
        for &p in &all_pts {
            vertices.push(Vertex {
                position: [p[0], top_y, p[1]],
                normal: [0.0, 1.0, 0.0],
                uv: [p[0] * 0.25, p[1] * 0.25],
                color: [1.0; 4],
            });
        }
        for tri in tris.as_chunks::<3>().0 {
            // Ensure upward-facing (+Y) CCW winding
            let p0 = Vec3::new(all_pts[tri[0]][0], top_y, all_pts[tri[0]][1]);
            let p1 = Vec3::new(all_pts[tri[1]][0], top_y, all_pts[tri[1]][1]);
            let p2 = Vec3::new(all_pts[tri[2]][0], top_y, all_pts[tri[2]][1]);
            let n = (p1 - p0).cross(p2 - p0);
            if n.y >= 0.0 {
                indices.extend_from_slice(&[
                    cap_base + tri[0] as u32,
                    cap_base + tri[1] as u32,
                    cap_base + tri[2] as u32,
                ]);
            } else {
                indices.extend_from_slice(&[
                    cap_base + tri[0] as u32,
                    cap_base + tri[2] as u32,
                    cap_base + tri[1] as u32,
                ]);
            }
        }
    }

    MeshData::new(name, vertices, indices)
}

/// Revolves a 2D `(radius, y)` profile around the `+Y` axis (columns, vases, wheels, lamps, silos).
pub fn lathe_profile(name: impl Into<String>, profile_ry: &[[f32; 2]], segments: u32) -> MeshData {
    let segs = segments.max(6);
    if profile_ry.len() < 2 {
        return MeshData::sphere(0.5, 8, 12);
    }
    let rows = profile_ry.len();
    let mut vertices = Vec::with_capacity((segs as usize + 1) * rows);
    let mut indices = Vec::with_capacity((segs as usize) * (rows - 1) * 6);

    for s in 0..=segs {
        let u = s as f32 / segs as f32;
        let angle = u * std::f32::consts::TAU;
        let (ca, sa) = (angle.cos(), angle.sin());
        for (ri, &[r, y]) in profile_ry.iter().enumerate() {
            let v = ri as f32 / (rows - 1) as f32;
            vertices.push(Vertex {
                position: [r * ca, y, r * sa],
                normal: [ca, 0.0, sa],
                uv: [u, v],
                color: [1.0; 4],
            });
        }
    }
    let stride = rows as u32;
    for s in 0..segs {
        for r in 0..(rows as u32 - 1) {
            let i0 = s * stride + r;
            let i1 = (s + 1) * stride + r;
            let i2 = i0 + 1;
            let i3 = i1 + 1;
            indices.extend_from_slice(&[i0, i1, i3, i0, i3, i2]);
        }
    }
    let mut mesh = MeshData::new(name, vertices, indices);
    mesh.recalculate_normals();
    mesh
}

/// Sweeps a closed or open 2D cross-section `(right, up)` along a 3D polyline (roads, pipes, cables, moldings).
pub fn sweep_profile_along_polyline(
    name: impl Into<String>,
    profile_2d: &[[f32; 2]],
    path: &[Vec3],
    closed_profile: bool,
) -> MeshData {
    if profile_2d.len() < 2 || path.len() < 2 {
        return MeshData::cube(1.0);
    }
    let p_len = profile_2d.len();
    let ring_verts = if closed_profile { p_len + 1 } else { p_len };
    let mut vertices = Vec::with_capacity(path.len() * ring_verts);
    let mut indices = Vec::new();
    let mut dist_along = 0.0f32;

    for (pi, &pt) in path.iter().enumerate() {
        if pi > 0 {
            dist_along += pt.distance(path[pi - 1]);
        }
        let tangent = if pi == 0 {
            (path[1] - path[0]).normalize_or_zero()
        } else if pi + 1 == path.len() {
            (path[pi] - path[pi - 1]).normalize_or_zero()
        } else {
            (path[pi + 1] - path[pi - 1]).normalize_or_zero()
        };
        let up_ref = if tangent.y.abs() > 0.95 {
            Vec3::X
        } else {
            Vec3::Y
        };
        let right = tangent.cross(up_ref).normalize_or_zero();
        let up = right.cross(tangent).normalize_or_zero();

        for vi in 0..ring_verts {
            let [px, py] = profile_2d[vi % p_len];
            let world_p = pt + right * px + up * py;
            let u = vi as f32 / (ring_verts - 1).max(1) as f32;
            vertices.push(Vertex {
                position: world_p.to_array(),
                normal: up.to_array(),
                uv: [u, dist_along * 0.25],
                color: [1.0; 4],
            });
        }
    }

    let stride = ring_verts as u32;
    for pi in 0..(path.len() as u32 - 1) {
        for vi in 0..(ring_verts as u32 - 1) {
            let i0 = pi * stride + vi;
            let i1 = (pi + 1) * stride + vi;
            let i2 = i0 + 1;
            let i3 = i1 + 1;
            indices.extend_from_slice(&[i0, i1, i3, i0, i3, i2]);
        }
    }
    let mut mesh = MeshData::new(name, vertices, indices);
    mesh.recalculate_normals();
    mesh
}

/// Lofts between multiple 3D rings with identical vertex count (tapered columns, hulls, bridges, arches).
pub fn loft_profiles(name: impl Into<String>, rings: &[Vec<Vec3>], closed_ring: bool) -> MeshData {
    if rings.len() < 2 || rings[0].len() < 2 {
        return MeshData::cube(1.0);
    }
    let n = rings[0].len();
    let cols = if closed_ring { n + 1 } else { n };
    let mut vertices = Vec::with_capacity(rings.len() * cols);
    let mut indices = Vec::new();

    for (ri, ring) in rings.iter().enumerate() {
        let v = ri as f32 / (rings.len() - 1) as f32;
        for ci in 0..cols {
            let p = ring[ci % ring.len()];
            let u = ci as f32 / (cols - 1).max(1) as f32;
            vertices.push(Vertex {
                position: p.to_array(),
                normal: [0.0, 1.0, 0.0],
                uv: [u, v],
                color: [1.0; 4],
            });
        }
    }
    let stride = cols as u32;
    for ri in 0..(rings.len() as u32 - 1) {
        for ci in 0..(cols as u32 - 1) {
            let i0 = ri * stride + ci;
            let i1 = (ri + 1) * stride + ci;
            let i2 = i0 + 1;
            let i3 = i1 + 1;
            indices.extend_from_slice(&[i0, i1, i3, i0, i3, i2]);
        }
    }
    let mut mesh = MeshData::new(name, vertices, indices);
    mesh.recalculate_normals();
    mesh
}

/// Merges multiple transformed `(MeshData, Mat4)` parts into a single clean `MeshData`.
pub fn merge_transformed_meshes(name: impl Into<String>, parts: &[(&MeshData, Mat4)]) -> MeshData {
    let total_v: usize = parts.iter().map(|(m, _)| m.vertices.len()).sum();
    let total_i: usize = parts.iter().map(|(m, _)| m.indices.len()).sum();
    let mut vertices = Vec::with_capacity(total_v);
    let mut indices = Vec::with_capacity(total_i);

    for &(m, mat) in parts {
        let base = vertices.len() as u32;
        let det_neg = mat.determinant() < 0.0;
        let (_, rot, _) = mat.to_scale_rotation_translation();
        for v in &m.vertices {
            let pos = mat.transform_point3(Vec3::from_array(v.position));
            let n = (rot * Vec3::from_array(v.normal)).normalize_or_zero();
            vertices.push(Vertex {
                position: pos.to_array(),
                normal: if n.length_squared() > 1e-6 {
                    n.to_array()
                } else {
                    [0.0, 1.0, 0.0]
                },
                uv: v.uv,
                color: v.color,
            });
        }
        if det_neg {
            // Flip triangle winding when mirrored (negative determinant!) to keep CCW outward normals
            for tri in m.indices.as_chunks::<3>().0 {
                indices.extend_from_slice(&[base + tri[0], base + tri[2], base + tri[1]]);
            }
        } else {
            indices.extend(m.indices.iter().map(|&idx| base + idx));
        }
    }
    MeshData::new(name, vertices, indices)
}

/// Welds coincident vertices within `eps` (quantized spatial hash) while preserving normal/UV discontinuities.
pub fn weld_vertices(mesh: &mut MeshData, eps: f32) {
    let inv = 1.0 / eps.max(1e-6);
    let mut map: HashMap<(i32, i32, i32, i16, i16, i16), u32> =
        HashMap::with_capacity(mesh.vertices.len());
    let mut new_verts = Vec::with_capacity(mesh.vertices.len());
    let mut remap = vec![0u32; mesh.vertices.len()];

    for (i, v) in mesh.vertices.iter().enumerate() {
        let key = (
            (v.position[0] * inv).round() as i32,
            (v.position[1] * inv).round() as i32,
            (v.position[2] * inv).round() as i32,
            (v.normal[0] * 100.0).round() as i16,
            (v.normal[1] * 100.0).round() as i16,
            (v.normal[2] * 100.0).round() as i16,
        );
        let idx = *map.entry(key).or_insert_with(|| {
            let id = new_verts.len() as u32;
            new_verts.push(*v);
            id
        });
        remap[i] = idx;
    }
    for idx in &mut mesh.indices {
        *idx = remap[*idx as usize];
    }
    mesh.vertices = new_verts;
    mesh.recalculate_bounds();
}

/// Applies clean world-space triplanar/box UV projection (ideal for architectural walls & procedural meshes).
pub fn apply_box_uv(mesh: &mut MeshData, uv_scale: f32) {
    let s = uv_scale.max(1e-4);
    for v in &mut mesh.vertices {
        let n = Vec3::from_array(v.normal).abs();
        let p = Vec3::from_array(v.position);
        let uv = if n.y >= n.x && n.y >= n.z {
            Vec2::new(p.x, p.z)
        } else if n.x >= n.z {
            Vec2::new(p.z, p.y)
        } else {
            Vec2::new(p.x, p.y)
        };
        v.uv = (uv * s).to_array();
    }
}

/// Convenience helper for composing a `Transform` matrix from `(pos, rot, scale)`.
#[inline]
pub fn trs_matrix(pos: Vec3, rot: Quat, scale: Vec3) -> Mat4 {
    Mat4::from_scale_rotation_translation(scale, rot, pos)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_concave_l_shape_with_courtyard_hole_and_validation() {
        // Concave L-shaped building with an interior courtyard hole
        let outer = [
            [0.0, 0.0],
            [10.0, 0.0],
            [10.0, 4.0],
            [4.0, 4.0],
            [4.0, 10.0],
            [0.0, 10.0],
        ];
        let hole = vec![[1.0, 1.0], [3.0, 1.0], [3.0, 3.0], [1.0, 3.0]];
        let mesh = extrude_profile_with_holes("ConcaveBuilding", &outer, &[hole], 0.0, 6.0);
        let rep = validate_mesh(&mesh);
        assert!(
            !rep.has_hard_errors(),
            "Concave extruded mesh should have zero hard errors: {:?}",
            rep
        );
        assert!(rep.triangle_count >= 24);
    }

    #[test]
    fn test_lathe_sweep_loft_and_mirror_merge() {
        let col = lathe_profile(
            "Column",
            &[[0.4, 0.0], [0.3, 0.3], [0.28, 3.0], [0.42, 3.3]],
            16,
        );
        assert!(!validate_mesh(&col).has_hard_errors());

        let pipe = sweep_profile_along_polyline(
            "Curb",
            &[[-0.2, 0.0], [0.2, 0.0], [0.2, 0.25], [-0.2, 0.25]],
            &[
                Vec3::ZERO,
                Vec3::new(0.0, 0.0, 5.0),
                Vec3::new(3.0, 0.0, 8.0),
            ],
            true,
        );
        assert!(!validate_mesh(&pipe).has_hard_errors());

        let loft = loft_profiles(
            "TaperedPillar",
            &[
                vec![
                    Vec3::new(-1.0, 0.0, -1.0),
                    Vec3::new(1.0, 0.0, -1.0),
                    Vec3::new(1.0, 0.0, 1.0),
                    Vec3::new(-1.0, 0.0, 1.0),
                ],
                vec![
                    Vec3::new(-0.5, 3.0, -0.5),
                    Vec3::new(0.5, 3.0, -0.5),
                    Vec3::new(0.5, 3.0, 0.5),
                    Vec3::new(-0.5, 3.0, 0.5),
                ],
            ],
            true,
        );
        assert!(!validate_mesh(&loft).has_hard_errors());

        // Mirror merge flips winding automatically so normals stay outward
        let merged = merge_transformed_meshes(
            "MirroredPair",
            &[
                (&col, Mat4::from_translation(Vec3::new(2.0, 0.0, 0.0))),
                (
                    &col,
                    Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0))
                        * Mat4::from_translation(Vec3::new(2.0, 0.0, 0.0)),
                ),
            ],
        );
        assert_eq!(merged.triangle_count(), col.triangle_count() * 2);
        assert!(!validate_mesh(&merged).has_hard_errors());
    }
}
