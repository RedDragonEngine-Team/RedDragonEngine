//! Level Design Blockout System & Procedural Mesh Modifiers.
//! Supports rapid prototyping (Boxes, Stairs, Ramps, Rooms, Arches, Extruded Polygons)
//! plus Bevel (smussare), Round/Smooth (arrotondare), and Extrude geometry operations.

use engine_core::mesh::{MeshData, Vertex};
use glam::{Vec2, Vec3};

/// Build a 3D mesh by extruding any 2D polygon footprint (convex or concave) vertically from `base_y`
/// to `base_y + height`. Delegates directly to `parametric::extrude_profile_with_holes` (`earcutr`).
pub fn extrude_polygon(
    name: impl Into<String>,
    footprint_xz: &[[f32; 2]],
    base_y: f32,
    height: f32,
) -> MeshData {
    crate::parametric::extrude_profile_with_holes(name, footprint_xz, &[], base_y, height)
}

/// Generate a staircase blockout mesh.
pub fn blockout_stairs(width: f32, height: f32, depth: f32, steps: u32) -> MeshData {
    let steps = steps.max(1);
    let step_h = height / steps as f32;
    let step_d = depth / steps as f32;
    let mut vertices = Vec::new();
    let mut indices = Vec::new();

    for s in 0..steps {
        let box_h = step_h * (s + 1) as f32;
        let z0 = s as f32 * step_d - depth * 0.5;
        let z1 = z0 + step_d;
        let x0 = -width * 0.5;
        let x1 = width * 0.5;
        let y0 = 0.0;
        let y1 = box_h;

        let cube_verts = [
            // Front
            (
                [0.0, 0.0, -1.0],
                [[x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0]],
            ),
            // Top
            (
                [0.0, 1.0, 0.0],
                [[x0, y1, z0], [x1, y1, z0], [x1, y1, z1], [x0, y1, z1]],
            ),
            // Left
            (
                [-1.0, 0.0, 0.0],
                [[x0, y0, z1], [x0, y0, z0], [x0, y1, z0], [x0, y1, z1]],
            ),
            // Right
            (
                [1.0, 0.0, 0.0],
                [[x1, y0, z0], [x1, y0, z1], [x1, y1, z1], [x1, y1, z0]],
            ),
            // Back
            (
                [0.0, 0.0, 1.0],
                [[x1, y0, z1], [x0, y0, z1], [x0, y1, z1], [x1, y1, z1]],
            ),
        ];
        for (normal, quad) in cube_verts {
            let base = vertices.len() as u32;
            for (k, p) in quad.iter().enumerate() {
                vertices.push(Vertex {
                    position: *p,
                    normal,
                    uv: [(k & 1) as f32, ((k >> 1) & 1) as f32],
                    color: [1.0; 4],
                });
            }
            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }
    MeshData::new("BlockoutStairs", vertices, indices)
}

/// Bevel / Chamfer (smussare) corners of a 2D polygon before extrusion or blockout.
pub fn bevel_polygon_2d(points: &[[f32; 2]], amount: f32, segments: u32) -> Vec<[f32; 2]> {
    let n = points.len();
    if n < 3 || amount <= 0.0 {
        return points.to_vec();
    }
    let segs = segments.max(1);
    let mut out = Vec::with_capacity(n * (segs as usize + 1));
    for i in 0..n {
        let prev = Vec2::from_array(points[(i + n - 1) % n]);
        let curr = Vec2::from_array(points[i]);
        let next = Vec2::from_array(points[(i + 1) % n]);

        let d1 = prev - curr;
        let d2 = next - curr;
        let l1 = d1.length();
        let l2 = d2.length();
        let cut = amount.min(l1 * 0.45).min(l2 * 0.45);
        if cut <= 1e-4 {
            out.push(curr.to_array());
            continue;
        }
        let p_start = curr + d1.normalize() * cut;
        let p_end = curr + d2.normalize() * cut;

        // Quadratic Bezier rounding along the corner (segs=1 => sharp chamfer/bevel, segs>1 => smooth round/arrotondamento)
        for s in 0..=segs {
            let t = s as f32 / segs as f32;
            let inv = 1.0 - t;
            let pt = p_start * (inv * inv) + curr * (2.0 * inv * t) + p_end * (t * t);
            out.push(pt.to_array());
        }
    }
    out
}

/// Apply Laplacian smoothing / rounding (arrotondare) to a 3D mesh.
pub fn round_mesh_vertices(mesh: &mut MeshData, iterations: u32, strength: f32) {
    let strength = strength.clamp(0.0, 1.0);
    let vcount = mesh.vertices.len();
    if vcount == 0 {
        return;
    }
    let mut neighbors: Vec<Vec<usize>> = vec![Vec::new(); vcount];
    for tri in mesh.indices.as_chunks::<3>().0 {
        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if a < vcount && b < vcount && c < vcount {
            neighbors[a].extend_from_slice(&[b, c]);
            neighbors[b].extend_from_slice(&[a, c]);
            neighbors[c].extend_from_slice(&[a, b]);
        }
    }
    for _ in 0..iterations {
        let prev: Vec<Vec3> = mesh
            .vertices
            .iter()
            .map(|v| Vec3::from_array(v.position))
            .collect();
        for i in 0..vcount {
            if neighbors[i].is_empty() {
                continue;
            }
            let mut avg = Vec3::ZERO;
            for &nb in &neighbors[i] {
                avg += prev[nb];
            }
            avg /= neighbors[i].len() as f32;
            let new_pos = prev[i].lerp(avg, strength);
            mesh.vertices[i].position = new_pos.to_array();
        }
    }
    mesh.recalculate_normals();
}
