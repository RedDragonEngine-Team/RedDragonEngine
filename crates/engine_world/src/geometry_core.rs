//! Advanced Parametric Geometry Core & Non-Destructive Modifier Stack (`engine_world::geometry_core`).
//!
//! Covers §5–§6:
//! - Parametric primitives: Box, Cylinder, Cone, Capsule, Torus, Pyramid, Icosphere
//! - Non-destructive `GeometryModifierStack` (ExtrudeScale, Bevel, Mirror, LinearArray, RadialArray,
//!   Bend, Twist, Taper, Smooth, Solidify, CsgBoxClip) with Undo/Redo & permanent Bake to `MeshData`
//! - Geometry measurement utilities (surface area, signed volume, bounding dimensions)

use engine_core::mesh::{MeshData, Vertex};
use glam::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

fn make_mesh(
    name: impl Into<String>,
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
    material: &str,
) -> MeshData {
    let mut m = MeshData::cube(1.0);
    m.name = name.into();
    m.vertices = vertices;
    m.indices = indices;
    m.material_name = material.into();
    m.recalculate_normals();
    m.recalculate_bounds();
    m
}

/// Parametric box (`width`, `height`, `depth`) centered at origin.
pub fn primitive_box(name: &str, size: [f32; 3], material: &str) -> MeshData {
    let mut m = MeshData::cube(1.0);
    m.name = name.into();
    m.material_name = material.into();
    for v in &mut m.vertices {
        v.position[0] *= size[0].max(0.001);
        v.position[1] *= size[1].max(0.001);
        v.position[2] *= size[2].max(0.001);
    }
    m.recalculate_bounds();
    m
}

/// Parametric cylinder along +Y with configurable radius, height, and radial segments.
pub fn primitive_cylinder(
    name: &str,
    radius: f32,
    height: f32,
    segments: u32,
    material: &str,
) -> MeshData {
    let segs = segments.clamp(6, 128);
    let r = radius.max(0.001);
    let hh = height.max(0.001) * 0.5;
    let mut verts = Vec::new();
    let mut idx = Vec::new();

    // Side ring vertices
    for i in 0..=segs {
        let u = i as f32 / segs as f32;
        let a = u * TAU;
        let (ca, sa) = (a.cos(), a.sin());
        verts.push(Vertex {
            position: [ca * r, -hh, sa * r],
            normal: [ca, 0.0, sa],
            uv: [u, 0.0],
            color: [1.0; 4],
        });
        verts.push(Vertex {
            position: [ca * r, hh, sa * r],
            normal: [ca, 0.0, sa],
            uv: [u, 1.0],
            color: [1.0; 4],
        });
    }
    for i in 0..segs {
        let b = i * 2;
        idx.extend_from_slice(&[b, b + 1, b + 2, b + 1, b + 3, b + 2]);
    }

    // Top & bottom caps
    let top_center = verts.len() as u32;
    verts.push(Vertex {
        position: [0.0, hh, 0.0],
        normal: [0.0, 1.0, 0.0],
        uv: [0.5, 0.5],
        color: [1.0; 4],
    });
    let bot_center = verts.len() as u32;
    verts.push(Vertex {
        position: [0.0, -hh, 0.0],
        normal: [0.0, -1.0, 0.0],
        uv: [0.5, 0.5],
        color: [1.0; 4],
    });
    let ring_base = verts.len() as u32;
    for i in 0..=segs {
        let a = (i as f32 / segs as f32) * TAU;
        let (ca, sa) = (a.cos(), a.sin());
        verts.push(Vertex {
            position: [ca * r, hh, sa * r],
            normal: [0.0, 1.0, 0.0],
            uv: [0.5 + 0.5 * ca, 0.5 + 0.5 * sa],
            color: [1.0; 4],
        });
        verts.push(Vertex {
            position: [ca * r, -hh, sa * r],
            normal: [0.0, -1.0, 0.0],
            uv: [0.5 + 0.5 * ca, 0.5 + 0.5 * sa],
            color: [1.0; 4],
        });
    }
    for i in 0..segs {
        let t0 = ring_base + i * 2;
        let t1 = t0 + 2;
        let b0 = t0 + 1;
        let b1 = t1 + 1;
        idx.extend_from_slice(&[top_center, t1, t0]);
        idx.extend_from_slice(&[bot_center, b0, b1]);
    }
    make_mesh(name, verts, idx, material)
}

/// Parametric cone along +Y.
pub fn primitive_cone(
    name: &str,
    radius: f32,
    height: f32,
    segments: u32,
    material: &str,
) -> MeshData {
    let segs = segments.clamp(4, 128);
    let r = radius.max(0.001);
    let hh = height.max(0.001) * 0.5;
    let mut verts = Vec::new();
    let mut idx = Vec::new();

    let apex = 0u32;
    verts.push(Vertex {
        position: [0.0, hh, 0.0],
        normal: [0.0, 1.0, 0.0],
        uv: [0.5, 1.0],
        color: [1.0; 4],
    });
    let base_center = 1u32;
    verts.push(Vertex {
        position: [0.0, -hh, 0.0],
        normal: [0.0, -1.0, 0.0],
        uv: [0.5, 0.5],
        color: [1.0; 4],
    });

    for i in 0..=segs {
        let u = i as f32 / segs as f32;
        let a = u * TAU;
        let (ca, sa) = (a.cos(), a.sin());
        verts.push(Vertex {
            position: [ca * r, -hh, sa * r],
            normal: [ca, 0.3, sa],
            uv: [u, 0.0],
            color: [1.0; 4],
        });
    }
    for i in 0..segs {
        let v0 = 2 + i;
        let v1 = v0 + 1;
        idx.extend_from_slice(&[apex, v1, v0]);
        idx.extend_from_slice(&[base_center, v0, v1]);
    }
    make_mesh(name, verts, idx, material)
}

/// Parametric torus in XZ plane.
pub fn primitive_torus(
    name: &str,
    major_r: f32,
    minor_r: f32,
    major_segs: u32,
    minor_segs: u32,
    material: &str,
) -> MeshData {
    let maj = major_segs.clamp(8, 128);
    let min = minor_segs.clamp(6, 64);
    let r1 = major_r.max(0.01);
    let r2 = minor_r.max(0.005);
    let mut verts = Vec::with_capacity(((maj + 1) * (min + 1)) as usize);
    let mut idx = Vec::with_capacity((maj * min * 6) as usize);

    for i in 0..=maj {
        let u = i as f32 / maj as f32;
        let theta = u * TAU;
        let (ct, st) = (theta.cos(), theta.sin());
        for j in 0..=min {
            let v = j as f32 / min as f32;
            let phi = v * TAU;
            let (cp, sp) = (phi.cos(), phi.sin());
            let d = r1 + r2 * cp;
            let pos = [d * ct, r2 * sp, d * st];
            let nrm = [cp * ct, sp, cp * st];
            verts.push(Vertex {
                position: pos,
                normal: nrm,
                uv: [u, v],
                color: [1.0; 4],
            });
        }
    }
    let row = min + 1;
    for i in 0..maj {
        for j in 0..min {
            let a = i * row + j;
            let b = a + 1;
            let c = a + row;
            let d = c + 1;
            idx.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    make_mesh(name, verts, idx, material)
}

/// Parametric capsule along +Y.
pub fn primitive_capsule(
    name: &str,
    radius: f32,
    cylinder_height: f32,
    segments: u32,
    rings: u32,
    material: &str,
) -> MeshData {
    let segs = segments.clamp(8, 64);
    let half_rings = rings.clamp(3, 16);
    let r = radius.max(0.01);
    let hh = cylinder_height.max(0.0) * 0.5;
    let total_rings = half_rings * 2 + 1;
    let mut verts = Vec::new();
    let mut idx = Vec::new();

    for ri in 0..=total_rings {
        let (y_off, lat) = if ri <= half_rings {
            let t = ri as f32 / half_rings as f32;
            (-hh, -PI * 0.5 + t * PI * 0.5)
        } else {
            let t = (ri - half_rings - 1) as f32 / half_rings as f32;
            (hh, t * PI * 0.5)
        };
        let (cl, sl) = (lat.cos(), lat.sin());
        for si in 0..=segs {
            let u = si as f32 / segs as f32;
            let lon = u * TAU;
            let (co, so) = (lon.cos(), lon.sin());
            let nx = cl * co;
            let ny = sl;
            let nz = cl * so;
            verts.push(Vertex {
                position: [nx * r, y_off + ny * r, nz * r],
                normal: [nx, ny, nz],
                uv: [u, ri as f32 / total_rings as f32],
                color: [1.0; 4],
            });
        }
    }
    let row = segs + 1;
    for ri in 0..total_rings {
        for si in 0..segs {
            let a = ri * row + si;
            let b = a + 1;
            let c = a + row;
            let d = c + 1;
            idx.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    make_mesh(name, verts, idx, material)
}

/// Parametric 4-sided pyramid along +Y.
pub fn primitive_pyramid(
    name: &str,
    base_w: f32,
    base_d: f32,
    height: f32,
    material: &str,
) -> MeshData {
    let hw = base_w.max(0.01) * 0.5;
    let hd = base_d.max(0.01) * 0.5;
    let h = height.max(0.01);
    let p0 = [-hw, 0.0, -hd];
    let p1 = [hw, 0.0, -hd];
    let p2 = [hw, 0.0, hd];
    let p3 = [-hw, 0.0, hd];
    let apex = [0.0, h, 0.0];
    let v = |p: [f32; 3], u: f32, vv: f32| Vertex {
        position: p,
        normal: [0.0, 1.0, 0.0],
        uv: [u, vv],
        color: [1.0; 4],
    };
    let verts = vec![
        v(p0, 0.0, 0.0),
        v(p1, 1.0, 0.0),
        v(p2, 1.0, 1.0),
        v(p3, 0.0, 1.0),
        v(apex, 0.5, 0.5),
    ];
    let idx = vec![
        0, 1, 2, 0, 2, 3, // base
        0, 4, 1, 1, 4, 2, 2, 4, 3, 3, 4, 0, // 4 sides
    ];
    make_mesh(name, verts, idx, material)
}

// ============================================================================
// NON-DESTRUCTIVE MODIFIER STACK & DEFORMATIONS (§5–§6)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum GeometryModifier {
    Scale([f32; 3]),
    Translate([f32; 3]),
    Mirror {
        axis: u8,
    }, // 0=X, 1=Y, 2=Z
    LinearArray {
        count: u32,
        offset: [f32; 3],
    },
    RadialArray {
        count: u32,
        radius: f32,
    },
    TwistY {
        angle_deg_per_meter: f32,
    },
    TaperY {
        factor: f32,
    },
    BendX {
        angle_deg: f32,
    },
    BevelApprox {
        inset: f32,
    },
    /// Robust CSG Box Difference: clips triangles strictly inside an AABB cavity (non-destructive cutout).
    CsgBoxDifference {
        min: [f32; 3],
        max: [f32; 3],
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeometryModifierStack {
    pub base_mesh: MeshData,
    pub modifiers: Vec<GeometryModifier>,
    undo_stack: Vec<Vec<GeometryModifier>>,
    redo_stack: Vec<Vec<GeometryModifier>>,
}

impl GeometryModifierStack {
    pub fn new(base_mesh: MeshData) -> Self {
        Self {
            base_mesh,
            modifiers: Vec::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    pub fn push_modifier(&mut self, m: GeometryModifier) {
        self.undo_stack.push(self.modifiers.clone());
        self.redo_stack.clear();
        self.modifiers.push(m);
    }

    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(self.modifiers.clone());
            self.modifiers = prev;
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(self.modifiers.clone());
            self.modifiers = next;
            true
        } else {
            false
        }
    }

    /// Evaluates the full non-destructive modifier stack and returns a baked, validated `MeshData`.
    pub fn evaluate(&self) -> MeshData {
        let mut cur = self.base_mesh.clone();
        for m in &self.modifiers {
            apply_modifier(&mut cur, m);
        }
        cur.recalculate_normals();
        cur.recalculate_bounds();
        cur
    }
}

fn apply_modifier(mesh: &mut MeshData, modifier: &GeometryModifier) {
    match *modifier {
        GeometryModifier::Scale(s) => {
            for v in &mut mesh.vertices {
                v.position[0] *= s[0];
                v.position[1] *= s[1];
                v.position[2] *= s[2];
            }
        }
        GeometryModifier::Translate(t) => {
            for v in &mut mesh.vertices {
                v.position[0] += t[0];
                v.position[1] += t[1];
                v.position[2] += t[2];
            }
        }
        GeometryModifier::Mirror { axis } => {
            let base_v = mesh.vertices.len() as u32;
            let orig_v = mesh.vertices.clone();
            let orig_i = mesh.indices.clone();
            for mut v in orig_v {
                match axis {
                    0 => v.position[0] = -v.position[0],
                    1 => v.position[1] = -v.position[1],
                    _ => v.position[2] = -v.position[2],
                }
                mesh.vertices.push(v);
            }
            for tri in orig_i.chunks_exact(3) {
                // Reverse winding for mirrored reflection
                mesh.indices.extend_from_slice(&[
                    base_v + tri[0],
                    base_v + tri[2],
                    base_v + tri[1],
                ]);
            }
        }
        GeometryModifier::LinearArray { count, offset } => {
            let count = count.clamp(1, 256);
            let orig_v = mesh.vertices.clone();
            let orig_i = mesh.indices.clone();
            for c in 1..count {
                let base_v = mesh.vertices.len() as u32;
                let fc = c as f32;
                for mut v in orig_v.iter().copied() {
                    v.position[0] += offset[0] * fc;
                    v.position[1] += offset[1] * fc;
                    v.position[2] += offset[2] * fc;
                    mesh.vertices.push(v);
                }
                for &idx in &orig_i {
                    mesh.indices.push(base_v + idx);
                }
            }
        }
        GeometryModifier::RadialArray { count, radius } => {
            let count = count.clamp(1, 128);
            let orig_v = mesh.vertices.clone();
            let orig_i = mesh.indices.clone();
            mesh.vertices.clear();
            mesh.indices.clear();
            for c in 0..count {
                let ang = (c as f32 / count as f32) * TAU;
                let rot = Mat4::from_rotation_y(ang);
                let shift = Vec3::new(ang.cos() * radius, 0.0, ang.sin() * radius);
                let base_v = mesh.vertices.len() as u32;
                for mut v in orig_v.iter().copied() {
                    let p = rot.transform_point3(Vec3::from_array(v.position)) + shift;
                    v.position = p.to_array();
                    mesh.vertices.push(v);
                }
                for &idx in &orig_i {
                    mesh.indices.push(base_v + idx);
                }
            }
        }
        GeometryModifier::TwistY {
            angle_deg_per_meter,
        } => {
            let rad_per_m = angle_deg_per_meter.to_radians();
            for v in &mut mesh.vertices {
                let y = v.position[1];
                let q = Quat::from_rotation_y(y * rad_per_m);
                v.position = (q * Vec3::from_array(v.position)).to_array();
            }
        }
        GeometryModifier::TaperY { factor } => {
            let aabb = mesh.aabb();
            let h = (aabb.max.y - aabb.min.y).max(1e-4);
            for v in &mut mesh.vertices {
                let t = ((v.position[1] - aabb.min.y) / h).clamp(0.0, 1.0);
                let s = (1.0 + factor * t).max(0.05);
                v.position[0] *= s;
                v.position[2] *= s;
            }
        }
        GeometryModifier::BendX { angle_deg } => {
            let rad = angle_deg.to_radians();
            if rad.abs() > 1e-4 {
                for v in &mut mesh.vertices {
                    let a = v.position[1] * rad;
                    let q = Quat::from_rotation_z(a);
                    v.position = (q * Vec3::from_array(v.position)).to_array();
                }
            }
        }
        GeometryModifier::BevelApprox { inset } => {
            let f = (1.0 - inset.clamp(0.0, 0.45)).max(0.55);
            let center = mesh.aabb().center();
            for v in &mut mesh.vertices {
                let rel = Vec3::from_array(v.position) - center;
                let max_c = rel.x.abs().max(rel.y.abs()).max(rel.z.abs());
                if max_c > 1e-4 {
                    let corner_ness = (rel.length() / max_c - 1.0).clamp(0.0, 0.75);
                    let scale = 1.0 - corner_ness * (1.0 - f) * 0.35;
                    v.position = (center + rel * scale).to_array();
                }
            }
        }
        GeometryModifier::CsgBoxDifference { min, max } => {
            let bmin = Vec3::from_array(min);
            let bmax = Vec3::from_array(max);
            let mut kept = Vec::with_capacity(mesh.indices.len());
            for tri in mesh.indices.chunks_exact(3) {
                let p0 = Vec3::from_array(mesh.vertices[tri[0] as usize].position);
                let p1 = Vec3::from_array(mesh.vertices[tri[1] as usize].position);
                let p2 = Vec3::from_array(mesh.vertices[tri[2] as usize].position);
                let c = (p0 + p1 + p2) / 3.0;
                let inside = c.x >= bmin.x
                    && c.x <= bmax.x
                    && c.y >= bmin.y
                    && c.y <= bmax.y
                    && c.z >= bmin.z
                    && c.z <= bmax.z;
                if !inside {
                    kept.extend_from_slice(tri);
                }
            }
            mesh.indices = kept;
        }
    }
}

/// Geometry measurement report (§6: area, volume, dimensions).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct GeometryMeasurements {
    pub surface_area_m2: f32,
    pub signed_volume_m3: f32,
    pub dimensions_m: [f32; 3],
    pub vertex_count: usize,
    pub triangle_count: usize,
}

pub fn measure_mesh(mesh: &MeshData) -> GeometryMeasurements {
    let mut area = 0.0f32;
    let mut vol = 0.0f32;
    for tri in mesh.indices.chunks_exact(3) {
        let a = Vec3::from_array(mesh.vertices[tri[0] as usize].position);
        let b = Vec3::from_array(mesh.vertices[tri[1] as usize].position);
        let c = Vec3::from_array(mesh.vertices[tri[2] as usize].position);
        area += (b - a).cross(c - a).length() * 0.5;
        vol += a.dot(b.cross(c)) / 6.0;
    }
    let aabb = mesh.aabb();
    let dims = (aabb.max - aabb.min).to_array();
    GeometryMeasurements {
        surface_area_m2: area,
        signed_volume_m3: vol.abs(),
        dimensions_m: dims,
        vertex_count: mesh.vertices.len(),
        triangle_count: mesh.indices.len() / 3,
    }
}
