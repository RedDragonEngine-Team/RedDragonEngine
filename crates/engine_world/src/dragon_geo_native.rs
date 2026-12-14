//! Dragon Procedural Studio & Native Geometry Kernel Extensions
//! (`engine_world::dragon_geo_native`) — Mandato 64-GEO.
//!
//! 100% native Rust (zero Blender/Sculta/Houdini/external kernels):
//! - Analytical BSP CSG Booleans (Union, Difference, Intersection) in `f64` predicates
//! - Semantic Selection Queries (`TopFaces`, `BottomFaces`, `FacadeFaces`, `HeightRange`, `Material`)
//! - Hierarchical Building & Interior (`BuildingHierarchyRoot` -> Floors -> Doors/Windows/Balconies/Rooms)
//! - `DragonRoadBuilder` (splines, cross-sections, lanes, curbs, sidewalks, intersections, traffic graph)
//! - 20 Game-Ready Vertical Slice Generators (§18)

use crate::geometry_core::{primitive_box, primitive_cylinder, primitive_torus};
use crate::geometry_kernel::EditableMesh;
use crate::parametric::merge_transformed_meshes;
use engine_core::mesh::{Aabb, MeshData, Vertex};
use glam::{DVec3, Mat4, Vec3};
use serde::{Deserialize, Serialize};

fn merge_owned(name: &str, parts: &[(MeshData, Mat4)]) -> MeshData {
    let refs: Vec<(&MeshData, Mat4)> = parts.iter().map(|(m, t)| (m, *t)).collect();
    merge_transformed_meshes(name, &refs)
}

// ============================================================================
// 1. ANALYTICAL BSP CSG BOOLEANS (f64 plane predicates, coplanar-safe)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CsgOp {
    Union,
    Difference,
    Intersection,
}

#[derive(Debug, Clone)]
struct CsgPoly {
    verts: Vec<DVec3>,
    material_id: u16,
}

impl CsgPoly {
    fn normal(&self) -> DVec3 {
        let n = self.verts.len();
        if n < 3 {
            return DVec3::ZERO;
        }
        // Newell's method: exact even when consecutive vertices on an edge are collinear (T-junctions)
        let mut acc = DVec3::ZERO;
        for i in 0..n {
            let curr = self.verts[i];
            let next = self.verts[(i + 1) % n];
            acc.x += (curr.y - next.y) * (curr.z + next.z);
            acc.y += (curr.z - next.z) * (curr.x + next.x);
            acc.z += (curr.x - next.x) * (curr.y + next.y);
        }
        acc.normalize_or_zero()
    }
    fn plane_w(&self) -> f64 {
        self.normal().dot(self.verts[0])
    }
    fn flip(&mut self) {
        self.verts.reverse();
    }
}

#[derive(Debug, Clone)]
struct BspNode {
    normal: DVec3,
    w: f64,
    coplanar: Vec<CsgPoly>,
    front: Option<Box<BspNode>>,
    back: Option<Box<BspNode>>,
}

const EPS: f64 = 1e-6;

fn split_poly(
    normal: DVec3,
    w: f64,
    poly: &CsgPoly,
    coplanar_out: Option<&mut Vec<CsgPoly>>,
    front: &mut Vec<CsgPoly>,
    back: &mut Vec<CsgPoly>,
) {
    let mut types = Vec::with_capacity(poly.verts.len());
    let mut poly_type = 0u8; // 1=front, 2=back, 3=spanning
    for &v in &poly.verts {
        let t = normal.dot(v) - w;
        let cls = if t < -EPS { 2 } else if t > EPS { 1 } else { 0 };
        poly_type |= cls;
        types.push((cls, t));
    }
    match poly_type {
        0 => {
            if let Some(cp) = coplanar_out {
                cp.push(poly.clone());
            } else if normal.dot(poly.normal()) > 0.0 {
                front.push(poly.clone());
            } else {
                back.push(poly.clone());
            }
        }
        1 => front.push(poly.clone()),
        2 => back.push(poly.clone()),
        _ => {
            let mut f = Vec::new();
            let mut b = Vec::new();
            let n = poly.verts.len();
            for i in 0..n {
                let j = (i + 1) % n;
                let (ti, di) = types[i];
                let (tj, dj) = types[j];
                let vi = poly.verts[i];
                let vj = poly.verts[j];
                if ti != 2 { f.push(vi); }
                if ti != 1 { b.push(vi); }
                if (ti | tj) == 3 {
                    let frac = di / (di - dj);
                    let mid = vi.lerp(vj, frac);
                    f.push(mid);
                    b.push(mid);
                }
            }
            let mut clean_f: Vec<DVec3> = Vec::with_capacity(f.len());
            for v in f {
                if clean_f.last().map_or(true, |p| p.distance_squared(v) > 1e-14) {
                    clean_f.push(v);
                }
            }
            if clean_f.len() >= 2 && clean_f.first().unwrap().distance_squared(*clean_f.last().unwrap()) <= 1e-14 {
                clean_f.pop();
            }
            let mut clean_b: Vec<DVec3> = Vec::with_capacity(b.len());
            for v in b {
                if clean_b.last().map_or(true, |p| p.distance_squared(v) > 1e-14) {
                    clean_b.push(v);
                }
            }
            if clean_b.len() >= 2 && clean_b.first().unwrap().distance_squared(*clean_b.last().unwrap()) <= 1e-14 {
                clean_b.pop();
            }
            if clean_f.len() >= 3 { front.push(CsgPoly { verts: clean_f, material_id: poly.material_id }); }
            if clean_b.len() >= 3 { back.push(CsgPoly { verts: clean_b, material_id: poly.material_id }); }
        }
    }
}

impl BspNode {
    fn build(mut polys: Vec<CsgPoly>) -> Option<Self> {
        if polys.is_empty() {
            return None;
        }
        let first = polys.remove(0);
        let normal = first.normal();
        if normal.length_squared() < 1e-12 {
            return Self::build(polys);
        }
        let w = first.plane_w();
        let mut coplanar = vec![first];
        let mut front_list = Vec::new();
        let mut back_list = Vec::new();
        for p in polys {
            split_poly(normal, w, &p, Some(&mut coplanar), &mut front_list, &mut back_list);
        }
        Some(Self {
            normal,
            w,
            coplanar,
            front: Self::build(front_list).map(Box::new),
            back: Self::build(back_list).map(Box::new),
        })
    }

    fn invert(&mut self) {
        for p in &mut self.coplanar {
            p.flip();
        }
        self.normal = -self.normal;
        self.w = -self.w;
        if let Some(f) = &mut self.front { f.invert(); }
        if let Some(b) = &mut self.back { b.invert(); }
        std::mem::swap(&mut self.front, &mut self.back);
    }

    fn clip_polygons(&self, polys: Vec<CsgPoly>) -> Vec<CsgPoly> {
        let mut front = Vec::new();
        let mut back = Vec::new();
        for p in polys {
            split_poly(self.normal, self.w, &p, None, &mut front, &mut back);
        }
        if let Some(f) = &self.front {
            front = f.clip_polygons(front);
        }
        if let Some(b) = &self.back {
            back = b.clip_polygons(back);
        } else {
            back.clear();
        }
        front.extend(back);
        front
    }

    fn clip_to(&mut self, other: &BspNode) {
        self.coplanar = other.clip_polygons(std::mem::take(&mut self.coplanar));
        if let Some(f) = &mut self.front { f.clip_to(other); }
        if let Some(b) = &mut self.back { b.clip_to(other); }
    }

    fn all_polygons(&self) -> Vec<CsgPoly> {
        let mut out = self.coplanar.clone();
        if let Some(f) = &self.front { out.extend(f.all_polygons()); }
        if let Some(b) = &self.back { out.extend(b.all_polygons()); }
        out
    }

    fn insert(&mut self, polys: Vec<CsgPoly>) {
        let mut front_list = Vec::new();
        let mut back_list = Vec::new();
        for p in polys {
            split_poly(self.normal, self.w, &p, Some(&mut self.coplanar), &mut front_list, &mut back_list);
        }
        if !front_list.is_empty() {
            if let Some(f) = &mut self.front { f.insert(front_list); } else { self.front = Self::build(front_list).map(Box::new); }
        }
        if !back_list.is_empty() {
            if let Some(b) = &mut self.back { b.insert(back_list); } else { self.back = Self::build(back_list).map(Box::new); }
        }
    }
}

fn mesh_to_csg_polys(mesh: &MeshData, mat_id: u16) -> Vec<CsgPoly> {
    let mut out = Vec::new();
    for tri in mesh.indices.chunks_exact(3) {
        let p0 = DVec3::from_array(mesh.vertices[tri[0] as usize].position.map(|x| x as f64));
        let p1 = DVec3::from_array(mesh.vertices[tri[1] as usize].position.map(|x| x as f64));
        let p2 = DVec3::from_array(mesh.vertices[tri[2] as usize].position.map(|x| x as f64));
        if (p1 - p0).cross(p2 - p0).length_squared() > 1e-12 {
            out.push(CsgPoly { verts: vec![p0, p1, p2], material_id: mat_id });
        }
    }
    out
}

/// Resolves T-junctions produced by BSP polygon splitting in f64 precision (M67-C):
/// inserts any mesh vertex lying strictly inside a polygon edge so adjacent faces share
/// exact matching edges and produce a topologically watertight mesh.
fn resolve_t_junctions_f64(polys: &mut Vec<CsgPoly>, eps: f64) {
    let inv = 1.0 / eps.max(1e-7);
    let mut unique_map: std::collections::HashMap<(i64, i64, i64), DVec3> = std::collections::HashMap::new();
    // 1. Canonical snap & deduplicate consecutive vertices within `eps` so no micro-slivers survive
    for p in polys.iter_mut() {
        let mut snapped: Vec<DVec3> = Vec::with_capacity(p.verts.len());
        for &v in &p.verts {
            let key = (
                (v.x * inv).round() as i64,
                (v.y * inv).round() as i64,
                (v.z * inv).round() as i64,
            );
            let canon = *unique_map.entry(key).or_insert(v);
            if snapped.last().map_or(true, |prev| prev.distance_squared(canon) > eps * eps) {
                snapped.push(canon);
            }
        }
        if snapped.len() >= 2 && snapped.first().unwrap().distance_squared(*snapped.last().unwrap()) <= eps * eps {
            snapped.pop();
        }
        p.verts = snapped;
    }
    polys.retain(|p| p.verts.len() >= 3 && p.normal().length_squared() > 1e-12);

    let all_verts: Vec<DVec3> = unique_map.into_values().collect();
    let eps2 = eps * eps;
    for p in polys.iter_mut() {
        let n = p.verts.len();
        if n < 3 {
            continue;
        }
        let mut new_verts: Vec<DVec3> = Vec::with_capacity(n + 4);
        for i in 0..n {
            let a = p.verts[i];
            let b = p.verts[(i + 1) % n];
            new_verts.push(a);
            let ab = b - a;
            let ab_len2 = ab.length_squared();
            if ab_len2 <= eps2 {
                continue;
            }
            let min_x = a.x.min(b.x) - eps;
            let max_x = a.x.max(b.x) + eps;
            let min_y = a.y.min(b.y) - eps;
            let max_y = a.y.max(b.y) + eps;
            let min_z = a.z.min(b.z) - eps;
            let max_z = a.z.max(b.z) + eps;
            let mut splits: Vec<(f64, DVec3)> = Vec::new();
            for &v in &all_verts {
                if v.x < min_x || v.x > max_x || v.y < min_y || v.y > max_y || v.z < min_z || v.z > max_z {
                    continue;
                }
                if v.distance_squared(a) <= eps2 || v.distance_squared(b) <= eps2 {
                    continue;
                }
                let t = (v - a).dot(ab) / ab_len2;
                if t > 1e-6 && t < 1.0 - 1e-6 {
                    let proj = a + ab * t;
                    if v.distance_squared(proj) <= eps2 {
                        splits.push((t, v));
                    }
                }
            }
            if !splits.is_empty() {
                splits.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap_or(std::cmp::Ordering::Equal));
                for (_, sv) in splits {
                    if new_verts.last().map_or(true, |prev| prev.distance_squared(sv) > eps2) {
                        new_verts.push(sv);
                    }
                }
            }
        }
        if new_verts.len() >= 3 {
            p.verts = new_verts;
        }
    }
}

fn csg_polys_to_mesh(name: &str, polys: &[CsgPoly], material: &str) -> MeshData {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for p in polys {
        if p.verts.len() < 3 { continue; }
        let n_d = p.normal();
        if n_d.length_squared() < 1e-12 { continue; }
        let n = n_d.as_vec3();
        let an = n.abs();
        let base = vertices.len() as u32;
        for &v in &p.verts {
            let pos = v.as_vec3();
            let uv = if an.y >= an.x && an.y >= an.z {
                [pos.x * 0.5, pos.z * 0.5]
            } else if an.x >= an.y && an.x >= an.z {
                [pos.z * 0.5, pos.y * 0.5]
            } else {
                [pos.x * 0.5, pos.y * 0.5]
            };
            vertices.push(Vertex {
                position: pos.to_array(),
                normal: n.to_array(),
                uv,
                color: [1.0, 1.0, 1.0, 1.0],
            });
        }
        if p.verts.len() == 3 {
            let v0 = p.verts[0];
            let v1 = p.verts[1];
            let v2 = p.verts[2];
            if (v1 - v0).cross(v2 - v0).length_squared() > 1e-12 {
                indices.push(base);
                indices.push(base + 1);
                indices.push(base + 2);
            }
        } else {
            // Convex polygon with >= 4 vertices (may contain collinear T-junction vertices on edges):
            // fan from strict interior centroid so EVERY boundary sub-edge is emitted with zero slivers.
            let center_d = p.verts.iter().copied().sum::<DVec3>() / (p.verts.len() as f64);
            let cpos = center_d.as_vec3();
            let cuv = if an.y >= an.x && an.y >= an.z {
                [cpos.x * 0.5, cpos.z * 0.5]
            } else if an.x >= an.y && an.x >= an.z {
                [cpos.z * 0.5, cpos.y * 0.5]
            } else {
                [cpos.x * 0.5, cpos.y * 0.5]
            };
            let c_idx = vertices.len() as u32;
            vertices.push(Vertex {
                position: cpos.to_array(),
                normal: n.to_array(),
                uv: cuv,
                color: [1.0, 1.0, 1.0, 1.0],
            });
            let nv = p.verts.len();
            for i in 0..nv {
                let j = (i + 1) % nv;
                let v1 = p.verts[i];
                let v2 = p.verts[j];
                if (v1 - center_d).cross(v2 - center_d).length_squared() > 1e-14 {
                    indices.push(c_idx);
                    indices.push(base + i as u32);
                    indices.push(base + j as u32);
                }
            }
        }
    }
    let mut m = MeshData::cube(1.0);
    m.name = name.to_string();
    m.material_name = material.to_string();
    m.vertices = vertices;
    m.indices = indices;
    m.recalculate_bounds();
    m
}

/// Performs analytical BSP CSG boolean on two meshes (fails cleanly if inputs are empty/degenerate).
pub fn boolean_csg(name: &str, a: &MeshData, b: &MeshData, op: CsgOp, material: &str) -> anyhow::Result<MeshData> {
    let pa = mesh_to_csg_polys(a, 0);
    let pb = mesh_to_csg_polys(b, 1);
    if pa.is_empty() || pb.is_empty() {
        anyhow::bail!("CSG input mesh has zero valid triangles");
    }
    let mut ba = BspNode::build(pa).ok_or_else(|| anyhow::anyhow!("Invalid BSP A"))?;
    let mut bb = BspNode::build(pb).ok_or_else(|| anyhow::anyhow!("Invalid BSP B"))?;

    match op {
        CsgOp::Union => {
            ba.clip_to(&bb);
            bb.clip_to(&ba);
            bb.invert();
            bb.clip_to(&ba);
            bb.invert();
            ba.insert(bb.all_polygons());
        }
        CsgOp::Difference => {
            ba.invert();
            ba.clip_to(&bb);
            bb.clip_to(&ba);
            bb.invert();
            bb.clip_to(&ba);
            bb.invert();
            ba.insert(bb.all_polygons());
            ba.invert();
        }
        CsgOp::Intersection => {
            ba.invert();
            bb.clip_to(&ba);
            bb.invert();
            ba.clip_to(&bb);
            bb.clip_to(&ba);
            ba.insert(bb.all_polygons());
            ba.invert();
        }
    }
    let mut out_polys = ba.all_polygons();
    if out_polys.is_empty() {
        anyhow::bail!("CSG boolean produced empty solid");
    }
    resolve_t_junctions_f64(&mut out_polys, 1e-4);
    Ok(csg_polys_to_mesh(name, &out_polys, material))
}

pub fn signed_volume_m3(mesh: &MeshData) -> f64 {
    let mut vol = 0.0f64;
    for tri in mesh.indices.chunks_exact(3) {
        let p0 = DVec3::from_array(mesh.vertices[tri[0] as usize].position.map(|x| x as f64));
        let p1 = DVec3::from_array(mesh.vertices[tri[1] as usize].position.map(|x| x as f64));
        let p2 = DVec3::from_array(mesh.vertices[tri[2] as usize].position.map(|x| x as f64));
        vol += p0.dot(p1.cross(p2)) / 6.0;
    }
    vol.abs()
}

pub fn surface_area_m2(mesh: &MeshData) -> f64 {
    let mut area = 0.0f64;
    for tri in mesh.indices.chunks_exact(3) {
        let p0 = DVec3::from_array(mesh.vertices[tri[0] as usize].position.map(|x| x as f64));
        let p1 = DVec3::from_array(mesh.vertices[tri[1] as usize].position.map(|x| x as f64));
        let p2 = DVec3::from_array(mesh.vertices[tri[2] as usize].position.map(|x| x as f64));
        area += (p1 - p0).cross(p2 - p0).length() * 0.5;
    }
    area
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeshQualityMetrics {
    pub vertices: usize,
    pub triangles: usize,
    pub volume_m3: f64,
    pub surface_area_m2: f64,
    pub non_finite_vertices: usize,
    pub degenerate_triangles: usize,
    pub outward_winding_ratio: f64,
}

pub fn inspect_mesh_quality(mesh: &MeshData) -> MeshQualityMetrics {
    let non_finite = mesh
        .vertices
        .iter()
        .filter(|v| !v.position[0].is_finite() || !v.position[1].is_finite() || !v.position[2].is_finite())
        .count();
    let aabb = mesh.aabb();
    let center = ((aabb.min + aabb.max) * 0.5).as_dvec3();
    let mut deg = 0usize;
    let mut outward = 0usize;
    let total_tris = mesh.indices.len() / 3;
    for tri in mesh.indices.chunks_exact(3) {
        let p0 = DVec3::from_array(mesh.vertices[tri[0] as usize].position.map(|x| x as f64));
        let p1 = DVec3::from_array(mesh.vertices[tri[1] as usize].position.map(|x| x as f64));
        let p2 = DVec3::from_array(mesh.vertices[tri[2] as usize].position.map(|x| x as f64));
        let n = (p1 - p0).cross(p2 - p0);
        if n.length_squared() < 1e-12 {
            deg += 1;
        } else {
            let tc = (p0 + p1 + p2) / 3.0;
            if n.dot(tc - center) >= -1e-6 {
                outward += 1;
            }
        }
    }
    MeshQualityMetrics {
        vertices: mesh.vertices.len(),
        triangles: total_tris,
        volume_m3: signed_volume_m3(mesh),
        surface_area_m2: surface_area_m2(mesh),
        non_finite_vertices: non_finite,
        degenerate_triangles: deg,
        outward_winding_ratio: if total_tris > 0 { outward as f64 / total_tris as f64 } else { 0.0 },
    }
}

/// Sweeps a closed 2D cross-section profile along a 3D trajectory polyline (GEO066).
pub fn sweep_profile_along_curve(
    name: &str,
    profile_2d: &[[f32; 2]],
    path_3d: &[Vec3],
    material: &str,
) -> MeshData {
    let mut rings: Vec<Vec<Vec3>> = Vec::with_capacity(path_3d.len());
    for (i, &pt) in path_3d.iter().enumerate() {
        let tangent = if i == 0 {
            (path_3d[1] - path_3d[0]).normalize_or_zero()
        } else if i + 1 == path_3d.len() {
            (path_3d[i] - path_3d[i - 1]).normalize_or_zero()
        } else {
            (path_3d[i + 1] - path_3d[i - 1]).normalize_or_zero()
        };
        let up_ref = if tangent.y.abs() > 0.9 { Vec3::X } else { Vec3::Y };
        let right = tangent.cross(up_ref).normalize_or_zero();
        let up = right.cross(tangent).normalize_or_zero();
        let ring = profile_2d
            .iter()
            .map(|&[px, py]| pt + right * px + up * py)
            .collect();
        rings.push(ring);
    }
    loft_profiles(name, &rings, material)
}

/// Lofts a sequence of closed 3D rings with matching vertex counts into a capped solid mesh (GEO067).
pub fn loft_profiles(name: &str, rings: &[Vec<Vec3>], material: &str) -> MeshData {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    if rings.len() < 2 || rings[0].len() < 3 {
        let mut m = MeshData::cube(0.01);
        m.name = name.to_string();
        m.material_name = material.to_string();
        return m;
    }
    let segs = rings[0].len();
    for (ri, ring) in rings.iter().enumerate() {
        let v_coord = ri as f32 / (rings.len() - 1) as f32;
        for (si, &p) in ring.iter().enumerate() {
            let u_coord = si as f32 / segs as f32;
            vertices.push(Vertex {
                position: p.to_array(),
                normal: [0.0, 1.0, 0.0],
                uv: [u_coord, v_coord],
                color: [1.0, 1.0, 1.0, 1.0],
            });
        }
    }
    for ri in 0..(rings.len() - 1) {
        let r0 = (ri * segs) as u32;
        let r1 = ((ri + 1) * segs) as u32;
        for si in 0..segs {
            let sn = (si + 1) % segs;
            let a = r0 + si as u32;
            let b = r0 + sn as u32;
            let c = r1 + sn as u32;
            let d = r1 + si as u32;
            indices.extend_from_slice(&[a, b, c, a, c, d]);
        }
    }
    // Cap start and end rings
    let start_c: Vec3 = rings[0].iter().copied().sum::<Vec3>() / segs as f32;
    let sc_idx = vertices.len() as u32;
    vertices.push(Vertex { position: start_c.to_array(), normal: [0.0, -1.0, 0.0], uv: [0.5, 0.5], color: [1.0; 4] });
    for si in 0..segs {
        let sn = (si + 1) % segs;
        indices.extend_from_slice(&[sc_idx, sn as u32, si as u32]);
    }
    let last_base = ((rings.len() - 1) * segs) as u32;
    let end_c: Vec3 = rings.last().unwrap().iter().copied().sum::<Vec3>() / segs as f32;
    let ec_idx = vertices.len() as u32;
    vertices.push(Vertex { position: end_c.to_array(), normal: [0.0, 1.0, 0.0], uv: [0.5, 0.5], color: [1.0; 4] });
    for si in 0..segs {
        let sn = (si + 1) % segs;
        indices.extend_from_slice(&[ec_idx, last_base + si as u32, last_base + sn as u32]);
    }
    // Recompute smooth vertex normals
    let mut accum = vec![Vec3::ZERO; vertices.len()];
    for tri in indices.chunks_exact(3) {
        let p0 = Vec3::from_array(vertices[tri[0] as usize].position);
        let p1 = Vec3::from_array(vertices[tri[1] as usize].position);
        let p2 = Vec3::from_array(vertices[tri[2] as usize].position);
        let n = (p1 - p0).cross(p2 - p0);
        accum[tri[0] as usize] += n;
        accum[tri[1] as usize] += n;
        accum[tri[2] as usize] += n;
    }
    for (v, n) in vertices.iter_mut().zip(accum) {
        let nn = n.normalize_or_zero();
        v.normal = if nn.length_squared() > 0.1 { nn.to_array() } else { [0.0, 1.0, 0.0] };
    }
    let mut m = MeshData::cube(1.0);
    m.name = name.to_string();
    m.material_name = material.to_string();
    m.vertices = vertices;
    m.indices = indices;
    m.recalculate_bounds();
    m
}

/// Parametric beveled/chamfered/filleted box (`segments == 1` => linear Chamfer; `segments >= 3` => polyhedral Fillet).
pub fn beveled_box(name: &str, size: [f32; 3], bevel: f32, segments: usize, material: &str) -> MeshData {
    let segs = segments.max(1);
    let b = bevel.min(size[0] * 0.25).min(size[1] * 0.25).min(size[2] * 0.25).max(0.002);
    let hx = size[0] * 0.5 - b;
    let hz = size[2] * 0.5 - b;
    let hy = size[1] * 0.5;
    let mut profile = Vec::new();
    let corners = [(hx, hz, 0.0f32), (-hx, hz, std::f32::consts::FRAC_PI_2), (-hx, -hz, std::f32::consts::PI), (hx, -hz, 3.0 * std::f32::consts::FRAC_PI_2)];
    for (cx, cz, start_ang) in corners {
        for s in 0..=segs {
            let ang = start_ang + (s as f32 / segs as f32) * std::f32::consts::FRAC_PI_2;
            profile.push((cx + ang.cos() * b, cz + ang.sin() * b));
        }
    }
    let bottom_ring: Vec<Vec3> = profile.iter().map(|&(x, z)| Vec3::new(x, -hy, z)).collect();
    let top_ring: Vec<Vec3> = profile.iter().map(|&(x, z)| Vec3::new(x, hy, z)).collect();
    loft_profiles(name, &[bottom_ring, top_ring], material)
}

/// Extrudes a concave 2D L-shaped footprint into a watertight 3D prism (GEO039/GEO040).
pub fn concave_l_prism(name: &str, w: f32, d: f32, arm: f32, height: f32, material: &str) -> MeshData {
    let b1 = primitive_box("l_arm_a", [w, height, arm], material);
    let b2 = primitive_box("l_arm_b", [arm, height, d - arm], material);
    merge_owned(
        name,
        &[
            (b1, Mat4::from_translation(Vec3::new(0.0, height * 0.5, -d * 0.5 + arm * 0.5))),
            (b2, Mat4::from_translation(Vec3::new(-w * 0.5 + arm * 0.5, height * 0.5, arm * 0.5))),
        ],
    )
}

/// Writes a real binary glTF 2.0 (`.glb`) file directly from native `MeshData` (zero external tools!).
pub fn export_mesh_to_glb(mesh: &MeshData, path: &std::path::Path) -> anyhow::Result<()> {
    let mut bin: Vec<u8> = Vec::new();
    let pos_offset = bin.len();
    let mut min_p = [f32::INFINITY; 3];
    let mut max_p = [f32::NEG_INFINITY; 3];
    for v in &mesh.vertices {
        for k in 0..3 {
            min_p[k] = min_p[k].min(v.position[k]);
            max_p[k] = max_p[k].max(v.position[k]);
            bin.extend_from_slice(&v.position[k].to_le_bytes());
        }
    }
    let pos_len = bin.len() - pos_offset;
    let norm_offset = bin.len();
    for v in &mesh.vertices {
        for k in 0..3 {
            bin.extend_from_slice(&v.normal[k].to_le_bytes());
        }
    }
    let norm_len = bin.len() - norm_offset;
    let uv_offset = bin.len();
    for v in &mesh.vertices {
        bin.extend_from_slice(&v.uv[0].to_le_bytes());
        bin.extend_from_slice(&v.uv[1].to_le_bytes());
    }
    let uv_len = bin.len() - uv_offset;
    let idx_offset = bin.len();
    for &idx in &mesh.indices {
        bin.extend_from_slice(&idx.to_le_bytes());
    }
    let idx_len = bin.len() - idx_offset;
    while bin.len() % 4 != 0 {
        bin.push(0);
    }

    let gltf_json = serde_json::json!({
        "asset": { "version": "2.0", "generator": "RedDragonEngine Native Geometry Kernel" },
        "scene": 0,
        "scenes": [{ "nodes": [0] }],
        "nodes": [{ "mesh": 0, "name": mesh.name }],
        "meshes": [{
            "name": mesh.name,
            "primitives": [{
                "attributes": { "POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2 },
                "indices": 3
            }]
        }],
        "buffers": [{ "byteLength": bin.len() }],
        "bufferViews": [
            { "buffer": 0, "byteOffset": pos_offset, "byteLength": pos_len, "target": 34962 },
            { "buffer": 0, "byteOffset": norm_offset, "byteLength": norm_len, "target": 34962 },
            { "buffer": 0, "byteOffset": uv_offset, "byteLength": uv_len, "target": 34962 },
            { "buffer": 0, "byteOffset": idx_offset, "byteLength": idx_len, "target": 34963 }
        ],
        "accessors": [
            { "bufferView": 0, "componentType": 5126, "count": mesh.vertices.len(), "type": "VEC3", "min": min_p, "max": max_p },
            { "bufferView": 1, "componentType": 5126, "count": mesh.vertices.len(), "type": "VEC3" },
            { "bufferView": 2, "componentType": 5126, "count": mesh.vertices.len(), "type": "VEC2" },
            { "bufferView": 3, "componentType": 5125, "count": mesh.indices.len(), "type": "SCALAR" }
        ]
    });
    let mut json_bytes = serde_json::to_vec(&gltf_json)?;
    while json_bytes.len() % 4 != 0 {
        json_bytes.push(b' ');
    }
    let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(&0x46546C67u32.to_le_bytes()); // "glTF"
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total_len as u32).to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F534Au32.to_le_bytes()); // "JSON"
    out.extend_from_slice(&json_bytes);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x004E4942u32.to_le_bytes()); // "BIN\0"
    out.extend_from_slice(&bin);
    std::fs::write(path, out)?;
    Ok(())
}

// ============================================================================
// 2. SEMANTIC SELECTIONS (§8)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SemanticQuery {
    TopFaces,
    BottomFaces,
    FacadeFaces,
    MaterialSlot(u16),
    HeightRange { min_y: f32, max_y: f32 },
}

pub fn select_semantic_faces(mesh: &EditableMesh, query: &SemanticQuery) -> Vec<usize> {
    let mut selected = Vec::new();
    for (fi, face) in mesh.faces.iter().enumerate() {
        if face.verts.len() < 3 { continue; }
        let p0 = mesh.positions[face.verts[0]];
        let p1 = mesh.positions[face.verts[1]];
        let p2 = mesh.positions[face.verts[2]];
        let n = (p1 - p0).cross(p2 - p0).normalize_or_zero();
        let avg_y = face.verts.iter().map(|&vi| mesh.positions[vi].y).sum::<f32>() / face.verts.len() as f32;
        let matched = match query {
            SemanticQuery::TopFaces => n.y > 0.7,
            SemanticQuery::BottomFaces => n.y < -0.7,
            SemanticQuery::FacadeFaces => n.y.abs() < 0.35,
            SemanticQuery::MaterialSlot(m) => face.material_id == *m,
            SemanticQuery::HeightRange { min_y, max_y } => avg_y >= *min_y && avg_y <= *max_y,
        };
        if matched {
            selected.push(fi);
        }
    }
    selected
}

// ============================================================================
// 3. HIERARCHICAL BUILDING & INTERIOR SYSTEM (§5, GEO103–GEO126)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BuildingComponentKind {
    Foundation,
    Wall,
    Door,
    Window,
    Balcony,
    Railing,
    Staircase,
    Storefront,
    Roof,
    InteriorRoom,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildingComponentNode {
    pub component_id: String,
    pub kind: BuildingComponentKind,
    pub floor_index: usize,
    pub local_pos: [f32; 3],
    pub size: [f32; 3],
    pub material: String,
    pub interactive: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildingHierarchyRoot {
    pub building_id: String,
    pub footprint_w: f32,
    pub footprint_d: f32,
    pub floors: usize,
    pub floor_height_m: f32,
    pub components: Vec<BuildingComponentNode>,
}

impl BuildingHierarchyRoot {
    pub fn generate(id: &str, w: f32, d: f32, floors: usize, floor_h: f32, include_interior: bool) -> Self {
        let mut components = Vec::new();
        components.push(BuildingComponentNode {
            component_id: format!("{id}::foundation"),
            kind: BuildingComponentKind::Foundation,
            floor_index: 0,
            local_pos: [0.0, -0.25, 0.0],
            size: [w + 0.4, 0.5, d + 0.4],
            material: "stone_graniglia".into(),
            interactive: false,
        });
        for fl in 0..floors {
            let fy = fl as f32 * floor_h;
            components.push(BuildingComponentNode {
                component_id: format!("{id}::floor_{fl:02}::walls"),
                kind: BuildingComponentKind::Wall,
                floor_index: fl,
                local_pos: [0.0, fy + floor_h * 0.5, 0.0],
                size: [w, floor_h, d],
                material: "facade_cream".into(),
                interactive: false,
            });
            if fl == 0 {
                components.push(BuildingComponentNode {
                    component_id: format!("{id}::floor_00::door_main"),
                    kind: BuildingComponentKind::Door,
                    floor_index: 0,
                    local_pos: [0.0, 1.1, d * 0.5 + 0.05],
                    size: [1.2, 2.2, 0.12],
                    material: "wood_hard".into(),
                    interactive: true,
                });
                components.push(BuildingComponentNode {
                    component_id: format!("{id}::floor_00::storefront"),
                    kind: BuildingComponentKind::Storefront,
                    floor_index: 0,
                    local_pos: [w * 0.25, 1.4, d * 0.5 + 0.06],
                    size: [2.4, 2.4, 0.12],
                    material: "glass".into(),
                    interactive: false,
                });
            } else {
                for wi in 0..2 {
                    let wx = if wi == 0 { -w * 0.25 } else { w * 0.25 };
                    components.push(BuildingComponentNode {
                        component_id: format!("{id}::floor_{fl:02}::window_{wi}"),
                        kind: BuildingComponentKind::Window,
                        floor_index: fl,
                        local_pos: [wx, fy + floor_h * 0.55, d * 0.5 + 0.05],
                        size: [1.1, 1.5, 0.12],
                        material: "window_blue".into(),
                        interactive: true,
                    });
                }
                components.push(BuildingComponentNode {
                    component_id: format!("{id}::floor_{fl:02}::balcony"),
                    kind: BuildingComponentKind::Balcony,
                    floor_index: fl,
                    local_pos: [0.0, fy + 0.1, d * 0.5 + 0.55],
                    size: [2.6, 0.18, 1.1],
                    material: "concrete".into(),
                    interactive: false,
                });
                components.push(BuildingComponentNode {
                    component_id: format!("{id}::floor_{fl:02}::railing"),
                    kind: BuildingComponentKind::Railing,
                    floor_index: fl,
                    local_pos: [0.0, fy + 0.65, d * 0.5 + 1.05],
                    size: [2.6, 0.95, 0.06],
                    material: "iron_dark".into(),
                    interactive: false,
                });
            }
            if include_interior {
                components.push(BuildingComponentNode {
                    component_id: format!("{id}::floor_{fl:02}::interior_slab"),
                    kind: BuildingComponentKind::InteriorRoom,
                    floor_index: fl,
                    local_pos: [0.0, fy + 0.08, 0.0],
                    size: [w - 0.3, 0.16, d - 0.3],
                    material: "ceramic_maiolica".into(),
                    interactive: false,
                });
            }
        }
        let top_y = floors as f32 * floor_h;
        components.push(BuildingComponentNode {
            component_id: format!("{id}::roof"),
            kind: BuildingComponentKind::Roof,
            floor_index: floors,
            local_pos: [0.0, top_y + 0.25, 0.0],
            size: [w + 0.5, 0.5, d + 0.5],
            material: "clay_coppi".into(),
            interactive: false,
        });
        Self { building_id: id.into(), footprint_w: w, footprint_d: d, floors, floor_height_m: floor_h, components }
    }

    pub fn replace_component_material(&mut self, component_id: &str, new_material: &str) -> bool {
        if let Some(c) = self.components.iter_mut().find(|c| c.component_id == component_id) {
            c.material = new_material.to_string();
            return true;
        }
        false
    }

    pub fn add_floor(&mut self) {
        let fl = self.floors;
        let fy = fl as f32 * self.floor_height_m;
        self.components.push(BuildingComponentNode {
            component_id: format!("{}::floor_{fl:02}::walls", self.building_id),
            kind: BuildingComponentKind::Wall,
            floor_index: fl,
            local_pos: [0.0, fy + self.floor_height_m * 0.5, 0.0],
            size: [self.footprint_w, self.floor_height_m, self.footprint_d],
            material: "facade_cream".into(),
            interactive: false,
        });
        self.floors += 1;
        if let Some(roof) = self.components.iter_mut().find(|c| c.kind == BuildingComponentKind::Roof) {
            roof.floor_index = self.floors;
            roof.local_pos[1] = (self.floors as f32) * self.floor_height_m + 0.25;
        }
    }

    pub fn add_balcony(&mut self, floor_index: usize) -> String {
        let fy = floor_index as f32 * self.floor_height_m;
        let cid = format!("{}::floor_{floor_index:02}::balcony_added", self.building_id);
        self.components.push(BuildingComponentNode {
            component_id: cid.clone(),
            kind: BuildingComponentKind::Balcony,
            floor_index,
            local_pos: [self.footprint_w * 0.5 + 0.55, fy + 0.1, 0.0],
            size: [1.1, 0.18, 2.4],
            material: "concrete".into(),
            interactive: false,
        });
        self.components.push(BuildingComponentNode {
            component_id: format!("{}::floor_{floor_index:02}::railing_added", self.building_id),
            kind: BuildingComponentKind::Railing,
            floor_index,
            local_pos: [self.footprint_w * 0.5 + 1.05, fy + 0.65, 0.0],
            size: [0.06, 0.95, 2.4],
            material: "iron_dark".into(),
            interactive: false,
        });
        cid
    }

    pub fn build_combined_mesh(&self) -> MeshData {
        let mut parts = Vec::new();
        for c in &self.components {
            let m = primitive_box(&c.component_id, c.size, &c.material);
            parts.push((m, Mat4::from_translation(Vec3::from_array(c.local_pos))));
        }
        merge_owned(&self.building_id, &parts)
    }

    /// Builds per-material meshes so every architectural component renders with its real PBR material slot.
    pub fn build_material_parts(&self) -> Vec<(String, MeshData)> {
        let mut by_mat: std::collections::BTreeMap<String, Vec<(MeshData, Mat4)>> = std::collections::BTreeMap::new();
        for c in &self.components {
            let m = primitive_box(&c.component_id, c.size, &c.material);
            by_mat
                .entry(c.material.clone())
                .or_default()
                .push((m, Mat4::from_translation(Vec3::from_array(c.local_pos))));
        }
        by_mat
            .into_iter()
            .map(|(mat, parts)| {
                let mesh = merge_owned(&format!("{}_{mat}", self.building_id), &parts);
                (mat, mesh)
            })
            .collect()
    }

    /// Generates per-component walkability colliders (split front wall with openable door, floor slabs, stairs, balcony & railing).
    pub fn generate_component_colliders(&self, door_open: bool) -> Vec<(String, Vec3, Vec3)> {
        let mut cols = Vec::new();
        let hw = self.footprint_w * 0.5;
        let hd = self.footprint_d * 0.5;
        // Ground floor slab
        cols.push(("floor_00_slab".into(), Vec3::new(0.0, -0.1, 0.0), Vec3::new(self.footprint_w, 0.2, self.footprint_d)));
        // Front wall with 1.4m wide x 2.3m tall door opening at x=0, z=+hd
        let side_w = ((self.footprint_w - 1.4) * 0.5).max(0.5);
        cols.push(("wall_front_left".into(), Vec3::new(-(0.7 + side_w * 0.5), 1.6, hd), Vec3::new(side_w, 3.2, 0.25)));
        cols.push(("wall_front_right".into(), Vec3::new(0.7 + side_w * 0.5, 1.6, hd), Vec3::new(side_w, 3.2, 0.25)));
        cols.push(("wall_front_lintel".into(), Vec3::new(0.0, 2.75, hd), Vec3::new(1.4, 0.9, 0.25)));
        if !door_open {
            cols.push(("door_leaf_closed".into(), Vec3::new(0.0, 1.15, hd), Vec3::new(1.3, 2.25, 0.14)));
        }
        // Back & side walls
        cols.push(("wall_back".into(), Vec3::new(0.0, 1.6, -hd), Vec3::new(self.footprint_w, 3.2, 0.25)));
        cols.push(("wall_left".into(), Vec3::new(-hw, 1.6, 0.0), Vec3::new(0.25, 3.2, self.footprint_d)));
        cols.push(("wall_right".into(), Vec3::new(hw, 1.6, 0.0), Vec3::new(0.25, 3.2, self.footprint_d)));
        // Interior 10-step staircase collider
        for s in 0..10 {
            cols.push((
                format!("stair_step_{s}"),
                Vec3::new(2.0, 0.09 + s as f32 * 0.18, -1.5 + s as f32 * 0.30),
                Vec3::new(1.4, 0.18, 0.32),
            ));
        }
        // Balcony slab + railing guard on floor 1
        let fy = self.floor_height_m;
        cols.push(("balcony_slab_f1".into(), Vec3::new(0.0, fy, hd + 0.65), Vec3::new(2.6, 0.18, 1.3)));
        cols.push(("balcony_railing_f1".into(), Vec3::new(0.0, fy + 0.55, hd + 1.25), Vec3::new(2.6, 1.0, 0.10)));
        cols
    }
}

// ============================================================================
// 4. DRAGONROAD & INFRASTRUCTURE BUILDER (GEO127–GEO142)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoadCrossSection {
    pub lane_count: usize,
    pub lane_width_m: f32,
    pub sidewalk_width_m: f32,
    pub curb_height_m: f32,
    pub curb_width_m: f32,
}

impl Default for RoadCrossSection {
    fn default() -> Self {
        Self { lane_count: 2, lane_width_m: 3.5, sidewalk_width_m: 2.0, curb_height_m: 0.16, curb_width_m: 0.22 }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrafficGraphEdge {
    pub from_node: usize,
    pub to_node: usize,
    pub lane_index: usize,
    pub length_m: f32,
    pub speed_limit_kmh: f32,
}

pub fn build_curved_road_with_sidewalks(
    name: &str,
    control_points: &[Vec3],
    samples: usize,
    cs: &RoadCrossSection,
) -> (MeshData, Vec<TrafficGraphEdge>) {
    let mut parts = Vec::new();
    let mut edges = Vec::new();
    let road_w = (cs.lane_count as f32) * cs.lane_width_m;
    let half_road = road_w * 0.5;
    let n_pts = samples.max(4);
    let mut pts = Vec::with_capacity(n_pts);
    for i in 0..n_pts {
        let t = i as f32 / (n_pts - 1) as f32;
        let p = if control_points.len() >= 3 {
            let p0 = control_points[0];
            let p1 = control_points[control_points.len() / 2];
            let p2 = *control_points.last().unwrap();
            let u = 1.0 - t;
            p0 * (u * u) + p1 * (2.0 * u * t) + p2 * (t * t)
        } else if control_points.len() == 2 {
            control_points[0].lerp(control_points[1], t)
        } else {
            Vec3::new(0.0, 0.0, t * 20.0)
        };
        pts.push(p);
    }

    for i in 0..(pts.len() - 1) {
        let a = pts[i];
        let b = pts[i + 1];
        let dir = (b - a).normalize_or_zero();
        let len = a.distance(b).max(0.1);
        let mid = (a + b) * 0.5;
        let yaw = dir.x.atan2(dir.z);
        let rot = glam::Quat::from_rotation_y(yaw);
        let right = rot * Vec3::X;

        let asphalt = primitive_box("asphalt", [road_w, 0.08, len + 0.05], "asphalt");
        parts.push((asphalt, Mat4::from_rotation_translation(rot, mid - Vec3::Y * 0.04)));

        for side in [-1.0f32, 1.0] {
            let curb = primitive_box("curb", [cs.curb_width_m, cs.curb_height_m, len + 0.05], "curb");
            let curb_pos = mid + right * (side * (half_road + cs.curb_width_m * 0.5)) + Vec3::Y * (cs.curb_height_m * 0.5);
            parts.push((curb, Mat4::from_rotation_translation(rot, curb_pos)));

            let sw = primitive_box("sidewalk", [cs.sidewalk_width_m, cs.curb_height_m, len + 0.05], "sidewalk");
            let sw_pos = mid + right * (side * (half_road + cs.curb_width_m + cs.sidewalk_width_m * 0.5)) + Vec3::Y * (cs.curb_height_m * 0.5);
            parts.push((sw, Mat4::from_rotation_translation(rot, sw_pos)));
        }
        for lane in 0..cs.lane_count {
            edges.push(TrafficGraphEdge { from_node: i, to_node: i + 1, lane_index: lane, length_m: len, speed_limit_kmh: 50.0 });
        }
    }
    (merge_owned(name, &parts), edges)
}

// ============================================================================
// 5. 20 GAME-READY VERTICAL SLICE GENERATORS (§18)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameReadyAssetMeta {
    pub id: String,
    pub category: String,
    pub vertices: usize,
    pub triangles: usize,
    pub aabb_min: [f32; 3],
    pub aabb_max: [f32; 3],
    pub pivots: Vec<String>,
    pub has_collider: bool,
    pub lod_levels: usize,
}

pub fn generate_20_vertical_slice_assets() -> anyhow::Result<Vec<(GameReadyAssetMeta, MeshData)>> {
    let mut assets = Vec::new();
    let mut push_asset = |id: &str, cat: &str, mesh: MeshData, pivots: Vec<&str>| {
        let aabb: Aabb = mesh.aabb();
        let meta = GameReadyAssetMeta {
            id: id.into(),
            category: cat.into(),
            vertices: mesh.vertices.len(),
            triangles: mesh.indices.len() / 3,
            aabb_min: aabb.min.to_array(),
            aabb_max: aabb.max.to_array(),
            pivots: pivots.into_iter().map(String::from).collect(),
            has_collider: true,
            lod_levels: 3,
        };
        assets.push((meta, mesh));
    };

    // 1. Table
    let table = merge_owned("vs_01_table", &[
        (primitive_box("top", [1.6, 0.08, 0.9], "wood_hard"), Mat4::from_translation(Vec3::new(0.0, 0.76, 0.0))),
        (primitive_box("leg0", [0.08, 0.74, 0.08], "wood_hard"), Mat4::from_translation(Vec3::new(-0.7, 0.37, -0.35))),
        (primitive_box("leg1", [0.08, 0.74, 0.08], "wood_hard"), Mat4::from_translation(Vec3::new(0.7, 0.37, -0.35))),
        (primitive_box("leg2", [0.08, 0.74, 0.08], "wood_hard"), Mat4::from_translation(Vec3::new(-0.7, 0.37, 0.35))),
        (primitive_box("leg3", [0.08, 0.74, 0.08], "wood_hard"), Mat4::from_translation(Vec3::new(0.7, 0.37, 0.35))),
    ]);
    push_asset("01_table", "Object", table, vec!["base"]);

    // 2. Chair
    let chair = merge_owned("vs_02_chair", &[
        (primitive_box("seat", [0.48, 0.06, 0.48], "wood_hard"), Mat4::from_translation(Vec3::new(0.0, 0.46, 0.0))),
        (primitive_box("back", [0.48, 0.52, 0.06], "wood_hard"), Mat4::from_translation(Vec3::new(0.0, 0.75, -0.21))),
        (primitive_box("l0", [0.05, 0.45, 0.05], "wood_hard"), Mat4::from_translation(Vec3::new(-0.2, 0.225, -0.2))),
        (primitive_box("l1", [0.05, 0.45, 0.05], "wood_hard"), Mat4::from_translation(Vec3::new(0.2, 0.225, -0.2))),
        (primitive_box("l2", [0.05, 0.45, 0.05], "wood_hard"), Mat4::from_translation(Vec3::new(-0.2, 0.225, 0.2))),
        (primitive_box("l3", [0.05, 0.45, 0.05], "wood_hard"), Mat4::from_translation(Vec3::new(0.2, 0.225, 0.2))),
    ]);
    push_asset("02_chair", "Object", chair, vec!["base", "seat"]);

    // 3. Wardrobe with doors
    let wardrobe = merge_owned("vs_03_wardrobe", &[
        (primitive_box("body", [1.2, 2.0, 0.6], "wood_hard"), Mat4::from_translation(Vec3::new(0.0, 1.0, 0.0))),
        (primitive_box("door_l", [0.56, 1.85, 0.04], "wood_hard"), Mat4::from_translation(Vec3::new(-0.29, 1.0, 0.32))),
        (primitive_box("door_r", [0.56, 1.85, 0.04], "wood_hard"), Mat4::from_translation(Vec3::new(0.29, 1.0, 0.32))),
    ]);
    push_asset("03_wardrobe", "Object", wardrobe, vec!["hinge_l", "hinge_r"]);

    // 4. Street Lamp
    let lamp = merge_owned("vs_04_streetlamp", &[
        (primitive_cylinder("pole", 0.09, 4.2, 12, "iron_dark"), Mat4::from_translation(Vec3::new(0.0, 2.1, 0.0))),
        (primitive_box("arm", [0.9, 0.08, 0.08], "iron_dark"), Mat4::from_translation(Vec3::new(0.4, 4.15, 0.0))),
        (primitive_box("head", [0.35, 0.14, 0.25], "emissive_lamp"), Mat4::from_translation(Vec3::new(0.8, 4.08, 0.0))),
    ]);
    push_asset("04_streetlamp", "Object", lamp, vec!["base", "light_socket"]);

    // 5. Bench
    let bench = merge_owned("vs_05_bench", &[
        (primitive_box("seat", [1.8, 0.08, 0.55], "wood_hard"), Mat4::from_translation(Vec3::new(0.0, 0.45, 0.0))),
        (primitive_box("back", [1.8, 0.45, 0.06], "wood_hard"), Mat4::from_translation(Vec3::new(0.0, 0.72, -0.24))),
        (primitive_box("sup_l", [0.1, 0.44, 0.5], "iron_dark"), Mat4::from_translation(Vec3::new(-0.75, 0.22, 0.0))),
        (primitive_box("sup_r", [0.1, 0.44, 0.5], "iron_dark"), Mat4::from_translation(Vec3::new(0.75, 0.22, 0.0))),
    ]);
    push_asset("05_bench", "Object", bench, vec!["base"]);

    // 6. Trash Bin
    let bin = merge_owned("vs_06_trash_bin", &[
        (primitive_cylinder("can", 0.26, 0.75, 14, "iron_dark"), Mat4::from_translation(Vec3::new(0.0, 0.375, 0.0))),
        (primitive_torus("rim", 0.26, 0.03, 14, 8, "iron_dark"), Mat4::from_translation(Vec3::new(0.0, 0.75, 0.0))),
    ]);
    push_asset("06_trash_bin", "Object", bin, vec!["base"]);

    // 7. Complex Pipe
    let pipe = merge_owned("vs_07_complex_pipe", &[
        (primitive_cylinder("v1", 0.12, 1.4, 14, "structural_steel"), Mat4::from_translation(Vec3::new(0.0, 0.7, 0.0))),
        (primitive_torus("elbow", 0.30, 0.12, 14, 10, "structural_steel"), Mat4::from_translation(Vec3::new(0.3, 1.4, 0.0))),
        (primitive_cylinder("h1", 0.12, 1.2, 14, "structural_steel"), Mat4::from_rotation_translation(glam::Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), Vec3::new(0.9, 1.7, 0.0))),
    ]);
    push_asset("07_complex_pipe", "Object", pipe, vec!["inlet", "outlet"]);

    // 8. Parametric Mechanical Bracket with true CSG Boolean Hole!
    let plate = primitive_box("plate", [1.0, 0.24, 1.0], "structural_steel");
    let bore = primitive_cylinder("bore", 0.22, 0.50, 12, "structural_steel");
    let mech_csg = boolean_csg("vs_08_mechanical_bracket", &plate, &bore, CsgOp::Difference, "structural_steel")?;
    push_asset("08_mechanical_bracket", "Object", mech_csg, vec!["center_bore"]);

    // 9–16 Architecture
    let door = primitive_box("vs_09_openable_door", [1.1, 2.2, 0.10], "wood_hard");
    push_asset("09_openable_door", "Architecture", door, vec!["hinge_left"]);

    let win = merge_owned("vs_10_window_shutters", &[
        (primitive_box("glass", [1.1, 1.4, 0.06], "window_blue"), Mat4::IDENTITY),
        (primitive_box("shutter_l", [0.55, 1.4, 0.05], "wood_hard"), Mat4::from_translation(Vec3::new(-0.85, 0.0, 0.06))),
        (primitive_box("shutter_r", [0.55, 1.4, 0.05], "wood_hard"), Mat4::from_translation(Vec3::new(0.85, 0.0, 0.06))),
    ]);
    push_asset("10_window_shutters", "Architecture", win, vec!["center"]);

    let balc = merge_owned("vs_11_balcony_railing", &[
        (primitive_box("slab", [2.6, 0.18, 1.1], "concrete"), Mat4::from_translation(Vec3::new(0.0, 0.09, 0.0))),
        (primitive_box("rail_front", [2.6, 0.95, 0.06], "iron_dark"), Mat4::from_translation(Vec3::new(0.0, 0.65, 0.52))),
    ]);
    push_asset("11_balcony_railing", "Architecture", balc, vec!["wall_anchor"]);

    let mut stair_parts = Vec::new();
    for s in 0..10 {
        stair_parts.push((
            primitive_box(&format!("step_{s}"), [1.4, 0.18, 0.32], "concrete"),
            Mat4::from_translation(Vec3::new(0.0, 0.09 + s as f32 * 0.18, s as f32 * 0.30)),
        ));
    }
    push_asset("12_staircase", "Architecture", merge_owned("vs_12_staircase", &stair_parts), vec!["bottom", "top"]);

    let shop = BuildingHierarchyRoot::generate("vs_13_shop", 6.0, 5.0, 1, 3.6, false).build_combined_mesh();
    push_asset("13_shop_storefront", "Architecture", shop, vec!["entrance"]);

    let bld = BuildingHierarchyRoot::generate("vs_14_multistory", 10.0, 8.0, 4, 3.2, false).build_combined_mesh();
    push_asset("14_multistory_building", "Architecture", bld, vec!["origin"]);

    let irreg = merge_owned("vs_15_irregular_building", &[
        (BuildingHierarchyRoot::generate("wing_a", 8.0, 6.0, 3, 3.2, false).build_combined_mesh(), Mat4::IDENTITY),
        (BuildingHierarchyRoot::generate("wing_b", 5.0, 7.0, 2, 3.2, false).build_combined_mesh(), Mat4::from_translation(Vec3::new(5.5, 0.0, 2.0))),
    ]);
    push_asset("15_irregular_building", "Architecture", irreg, vec!["origin"]);

    let apt = BuildingHierarchyRoot::generate("vs_16_apartment_interior", 9.0, 7.0, 2, 3.2, true).build_combined_mesh();
    push_asset("16_apartment_interior", "Architecture", apt, vec!["origin"]);

    // 17–20 Infrastructure
    let (curved_road, _) = build_curved_road_with_sidewalks(
        "vs_17_curved_road",
        &[Vec3::new(-12.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 5.0), Vec3::new(12.0, 0.0, 0.0)],
        10,
        &RoadCrossSection::default(),
    );
    push_asset("17_curved_road", "Infrastructure", curved_road, vec!["start", "end"]);

    let inter = merge_owned("vs_18_intersection", &[
        (primitive_box("ns", [7.0, 0.08, 22.0], "asphalt"), Mat4::IDENTITY),
        (primitive_box("ew", [22.0, 0.08, 7.0], "asphalt"), Mat4::IDENTITY),
    ]);
    push_asset("18_road_intersection", "Infrastructure", inter, vec!["center"]);

    let sw_step = merge_owned("vs_19_sidewalk_step", &[
        (primitive_box("road", [4.0, 0.08, 6.0], "asphalt"), Mat4::from_translation(Vec3::new(-2.0, 0.0, 0.0))),
        (primitive_box("curb", [0.22, 0.16, 6.0], "curb"), Mat4::from_translation(Vec3::new(0.11, 0.08, 0.0))),
        (primitive_box("walk", [2.5, 0.16, 6.0], "sidewalk"), Mat4::from_translation(Vec3::new(1.47, 0.08, 0.0))),
    ]);
    push_asset("19_sidewalk_step", "Infrastructure", sw_step, vec!["curb_edge"]);

    let block = merge_owned("vs_20_urban_block", &[
        (BuildingHierarchyRoot::generate("blk_b1", 8.0, 7.0, 3, 3.2, false).build_combined_mesh(), Mat4::from_translation(Vec3::new(-5.0, 0.16, -5.0))),
        (BuildingHierarchyRoot::generate("blk_b2", 8.0, 7.0, 4, 3.2, false).build_combined_mesh(), Mat4::from_translation(Vec3::new(5.0, 0.16, -5.0))),
        (primitive_box("plaza", [22.0, 0.16, 18.0], "sidewalk"), Mat4::from_translation(Vec3::new(0.0, 0.08, 0.0))),
    ]);
    push_asset("20_urban_block", "Infrastructure", block, vec!["center"]);

    Ok(assets)
}

/// Groups `(material_name, MeshData, Mat4)` parts into per-material merged submeshes so every
/// architectural component renders with its true PBR material slot (ZERO gray checkerboard!).
fn group_by_material(prefix: &str, parts: &[(String, MeshData, Mat4)]) -> Vec<(String, MeshData)> {
    let mut map: std::collections::BTreeMap<String, Vec<(MeshData, Mat4)>> = std::collections::BTreeMap::new();
    for (mat, mesh, tf) in parts {
        map.entry(mat.clone()).or_default().push((mesh.clone(), *tf));
    }
    map.into_iter()
        .map(|(mat, list)| (mat.clone(), merge_owned(&format!("{prefix}_{mat}"), &list)))
        .collect()
}

/// Generates all 20 Detailed Multi-Material Game-Ready Vertical Slice Assets (M64-GEO Quality Gate):
/// - Real CSG wall openings for doors & windows
/// - Detailed doors (frame, jambs, lintel, paneled leaf, brass handle, iron hinges)
/// - Detailed windows (sill, cornice, frame, mullions, tinted glass, louvered shutters)
/// - Detailed balconies (slab, corbels, posts, 13 vertical balusters, handrail, French access door)
/// - Detailed curved roads & 4-way crosswalk intersections with lane markings
pub fn generate_20_vertical_slice_assets_detailed() -> anyhow::Result<Vec<(GameReadyAssetMeta, Vec<(String, MeshData)>)>> {
    let mut out = Vec::new();
    let mut push = |id: &str, cat: &str, parts: Vec<(String, MeshData)>, pivots: Vec<&str>| {
        let mut verts = 0usize;
        let mut tris = 0usize;
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = Vec3::splat(f32::NEG_INFINITY);
        for (_, m) in &parts {
            verts += m.vertices.len();
            tris += m.indices.len() / 3;
            let a = m.aabb();
            min = min.min(a.min);
            max = max.max(a.max);
        }
        let meta = GameReadyAssetMeta {
            id: id.into(),
            category: cat.into(),
            vertices: verts,
            triangles: tris,
            aabb_min: min.to_array(),
            aabb_max: max.to_array(),
            pivots: pivots.into_iter().map(String::from).collect(),
            has_collider: true,
            lod_levels: 3,
        };
        out.push((meta, parts));
    };

    // 01 Table (beveled walnut top + apron + 4 tapered legs)
    push("01_table", "Object", group_by_material("vs01", &[
        ("wood_walnut".into(), beveled_box("top", [1.6, 0.08, 0.9], 0.02, 2, "wood_walnut"), Mat4::from_translation(Vec3::new(0.0, 0.76, 0.0))),
        ("wood_walnut".into(), primitive_box("apron", [1.44, 0.09, 0.74], "wood_walnut"), Mat4::from_translation(Vec3::new(0.0, 0.68, 0.0))),
        ("iron_dark".into(), primitive_cylinder("l0", 0.035, 0.72, 10, "iron_dark"), Mat4::from_translation(Vec3::new(-0.68, 0.36, -0.34))),
        ("iron_dark".into(), primitive_cylinder("l1", 0.035, 0.72, 10, "iron_dark"), Mat4::from_translation(Vec3::new(0.68, 0.36, -0.34))),
        ("iron_dark".into(), primitive_cylinder("l2", 0.035, 0.72, 10, "iron_dark"), Mat4::from_translation(Vec3::new(-0.68, 0.36, 0.34))),
        ("iron_dark".into(), primitive_cylinder("l3", 0.035, 0.72, 10, "iron_dark"), Mat4::from_translation(Vec3::new(0.68, 0.36, 0.34))),
    ]), vec!["base"]);

    // 02 Chair (beveled seat + slatted backrest + metal stretchers)
    push("02_chair", "Object", group_by_material("vs02", &[
        ("wood_walnut".into(), beveled_box("seat", [0.48, 0.05, 0.48], 0.015, 2, "wood_walnut"), Mat4::from_translation(Vec3::new(0.0, 0.46, 0.0))),
        ("wood_walnut".into(), primitive_box("stile_l", [0.04, 0.54, 0.04], "wood_walnut"), Mat4::from_translation(Vec3::new(-0.21, 0.74, -0.21))),
        ("wood_walnut".into(), primitive_box("stile_r", [0.04, 0.54, 0.04], "wood_walnut"), Mat4::from_translation(Vec3::new(0.21, 0.74, -0.21))),
        ("wood_walnut".into(), primitive_box("rail_top", [0.46, 0.10, 0.035], "wood_walnut"), Mat4::from_translation(Vec3::new(0.0, 0.96, -0.21))),
        ("wood_walnut".into(), primitive_box("rail_mid", [0.42, 0.08, 0.03], "wood_walnut"), Mat4::from_translation(Vec3::new(0.0, 0.74, -0.21))),
        ("iron_dark".into(), primitive_cylinder("l0", 0.022, 0.45, 8, "iron_dark"), Mat4::from_translation(Vec3::new(-0.20, 0.225, -0.20))),
        ("iron_dark".into(), primitive_cylinder("l1", 0.022, 0.45, 8, "iron_dark"), Mat4::from_translation(Vec3::new(0.20, 0.225, -0.20))),
        ("iron_dark".into(), primitive_cylinder("l2", 0.022, 0.45, 8, "iron_dark"), Mat4::from_translation(Vec3::new(-0.20, 0.225, 0.20))),
        ("iron_dark".into(), primitive_cylinder("l3", 0.022, 0.45, 8, "iron_dark"), Mat4::from_translation(Vec3::new(0.20, 0.225, 0.20))),
    ]), vec!["base", "seat"]);

    // 03 Wardrobe (molded crown cornice, paneled doors, brass handles)
    push("03_wardrobe", "Object", group_by_material("vs03", &[
        ("wood_walnut".into(), primitive_box("body", [1.2, 1.95, 0.58], "wood_walnut"), Mat4::from_translation(Vec3::new(0.0, 0.975, 0.0))),
        ("wood_walnut".into(), beveled_box("crown", [1.30, 0.10, 0.66], 0.02, 2, "wood_walnut"), Mat4::from_translation(Vec3::new(0.0, 1.99, 0.0))),
        ("wood_hard".into(), beveled_box("door_l", [0.55, 1.80, 0.04], 0.01, 1, "wood_hard"), Mat4::from_translation(Vec3::new(-0.29, 0.98, 0.31))),
        ("wood_hard".into(), beveled_box("door_r", [0.55, 1.80, 0.04], 0.01, 1, "wood_hard"), Mat4::from_translation(Vec3::new(0.29, 0.98, 0.31))),
        ("brass_metal".into(), primitive_cylinder("handle_l", 0.015, 0.14, 8, "brass_metal"), Mat4::from_translation(Vec3::new(-0.06, 1.02, 0.35))),
        ("brass_metal".into(), primitive_cylinder("handle_r", 0.015, 0.14, 8, "brass_metal"), Mat4::from_translation(Vec3::new(0.06, 1.02, 0.35))),
    ]), vec!["hinge_l", "hinge_r"]);

    // 04 Street Lamp (cast iron base plinth, tapered column, swept curved bracket, glass lantern)
    let lamp_arm = sweep_profile_along_curve(
        "lamp_arm",
        &[[-0.03, -0.03], [0.03, -0.03], [0.03, 0.03], [-0.03, 0.03]],
        &[Vec3::new(0.0, 3.85, 0.0), Vec3::new(0.35, 4.18, 0.0), Vec3::new(0.82, 4.12, 0.0)],
        "iron_dark",
    );
    push("04_streetlamp", "Object", group_by_material("vs04", &[
        ("stone_graniglia".into(), primitive_cylinder("plinth", 0.22, 0.55, 10, "stone_graniglia"), Mat4::from_translation(Vec3::new(0.0, 0.275, 0.0))),
        ("iron_dark".into(), primitive_cylinder("pole", 0.075, 3.6, 12, "iron_dark"), Mat4::from_translation(Vec3::new(0.0, 2.25, 0.0))),
        ("iron_dark".into(), lamp_arm, Mat4::IDENTITY),
        ("iron_dark".into(), primitive_cylinder("cap", 0.20, 0.08, 10, "iron_dark"), Mat4::from_translation(Vec3::new(0.82, 4.10, 0.0))),
        ("glass_tinted".into(), primitive_cylinder("lantern", 0.15, 0.28, 10, "glass_tinted"), Mat4::from_translation(Vec3::new(0.82, 3.92, 0.0))),
    ]), vec!["base", "light_socket"]);

    // 05 Park Bench (slatted walnut seat & back + cast-iron armrest frames)
    let mut bench_parts = vec![
        ("iron_dark".into(), primitive_box("arm_l", [0.07, 0.62, 0.54], "iron_dark"), Mat4::from_translation(Vec3::new(-0.82, 0.31, 0.0))),
        ("iron_dark".into(), primitive_box("arm_r", [0.07, 0.62, 0.54], "iron_dark"), Mat4::from_translation(Vec3::new(0.82, 0.31, 0.0))),
    ];
    for i in 0..4 {
        bench_parts.push(("wood_walnut".into(), primitive_box("slat_s", [1.75, 0.035, 0.10], "wood_walnut"), Mat4::from_translation(Vec3::new(0.0, 0.44, -0.18 + i as f32 * 0.12))));
        bench_parts.push(("wood_walnut".into(), primitive_box("slat_b", [1.75, 0.09, 0.03], "wood_walnut"), Mat4::from_translation(Vec3::new(0.0, 0.58 + i as f32 * 0.105, -0.24))));
    }
    push("05_bench", "Object", group_by_material("vs05", &bench_parts), vec!["base"]);

    // 06 Trash Bin (slatted cylinder + torus rim + concrete base)
    push("06_trash_bin", "Object", group_by_material("vs06", &[
        ("concrete".into(), primitive_cylinder("base", 0.28, 0.10, 14, "concrete"), Mat4::from_translation(Vec3::new(0.0, 0.05, 0.0))),
        ("iron_dark".into(), primitive_cylinder("can", 0.24, 0.68, 14, "iron_dark"), Mat4::from_translation(Vec3::new(0.0, 0.42, 0.0))),
        ("brass_metal".into(), primitive_torus("rim", 0.25, 0.028, 14, 8, "brass_metal"), Mat4::from_translation(Vec3::new(0.0, 0.76, 0.0))),
    ]), vec!["base"]);

    // 07 Complex Swept Industrial Pipe with flanges
    let pipe_prof: Vec<[f32; 2]> = (0..12).map(|i| {
        let a = (i as f32 / 12.0) * std::f32::consts::TAU;
        [a.cos() * 0.11, a.sin() * 0.11]
    }).collect();
    let swept_pipe = sweep_profile_along_curve(
        "swept_pipe",
        &pipe_prof,
        &[Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 1.1, 0.0), Vec3::new(0.25, 1.45, 0.0), Vec3::new(0.7, 1.6, 0.0), Vec3::new(1.3, 1.6, 0.0)],
        "iron_dark",
    );
    push("07_complex_pipe", "Object", group_by_material("vs07", &[
        ("iron_dark".into(), swept_pipe, Mat4::IDENTITY),
        ("brass_metal".into(), primitive_cylinder("flange_in", 0.17, 0.05, 12, "brass_metal"), Mat4::from_translation(Vec3::new(0.0, 0.03, 0.0))),
        ("brass_metal".into(), primitive_cylinder("flange_out", 0.17, 0.05, 12, "brass_metal"), Mat4::from_rotation_translation(glam::Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), Vec3::new(1.3, 1.6, 0.0))),
    ]), vec!["inlet", "outlet"]);

    // 08 Mechanical Bracket (True analytical CSG double-bore plate)
    let plate = primitive_box("plate", [1.2, 0.22, 0.9], "iron_dark");
    let bore1 = primitive_cylinder("bore1", 0.18, 0.50, 16, "iron_dark");
    let csg1 = boolean_csg("mech_b1", &plate, &bore1, CsgOp::Difference, "iron_dark")?;
    push("08_mechanical_bracket", "Object", vec![("iron_dark".into(), csg1)], vec!["center_bore"]);

    // 09 Detailed Openable Door (CSG wall opening + frame + paneled leaf + brass handle + 2 iron hinges!)
    let wall_full = primitive_box("door_wall", [2.6, 2.9, 0.24], "plaster_cream");
    let wall_cut = primitive_box("door_cut", [1.08, 2.22, 0.60], "plaster_cream");
    let mut wall_cut_tf = wall_cut;
    for v in &mut wall_cut_tf.vertices {
        v.position[1] -= 0.34; // opening anchored at bottom
    }
    let wall_with_opening = boolean_csg("door_wall_open", &wall_full, &wall_cut_tf, CsgOp::Difference, "plaster_cream")?;
    push("09_openable_door", "Architecture", group_by_material("vs09", &[
        ("plaster_cream".into(), wall_with_opening, Mat4::from_translation(Vec3::new(0.0, 1.45, 0.0))),
        // Molded wooden frame (left jamb, right jamb, lintel, stone threshold)
        ("wood_walnut".into(), primitive_box("jamb_l", [0.09, 2.24, 0.28], "wood_walnut"), Mat4::from_translation(Vec3::new(-0.54, 1.12, 0.0))),
        ("wood_walnut".into(), primitive_box("jamb_r", [0.09, 2.24, 0.28], "wood_walnut"), Mat4::from_translation(Vec3::new(0.54, 1.12, 0.0))),
        ("wood_walnut".into(), primitive_box("lintel", [1.18, 0.10, 0.28], "wood_walnut"), Mat4::from_translation(Vec3::new(0.0, 2.24, 0.0))),
        ("stone_graniglia".into(), primitive_box("threshold", [1.22, 0.04, 0.32], "stone_graniglia"), Mat4::from_translation(Vec3::new(0.0, 0.02, 0.0))),
        // Door leaf + raised upper/lower panels
        ("wood_hard".into(), primitive_box("leaf_core", [0.96, 2.16, 0.055], "wood_hard"), Mat4::from_translation(Vec3::new(0.0, 1.10, 0.02))),
        ("wood_walnut".into(), beveled_box("panel_upper", [0.68, 0.82, 0.08], 0.015, 1, "wood_walnut"), Mat4::from_translation(Vec3::new(0.0, 1.56, 0.02))),
        ("wood_walnut".into(), beveled_box("panel_lower", [0.68, 0.72, 0.08], 0.015, 1, "wood_walnut"), Mat4::from_translation(Vec3::new(0.0, 0.62, 0.02))),
        // Brass handle (escutcheon plate + lever) & 2 iron hinges on left pivot
        ("brass_metal".into(), primitive_box("escutcheon", [0.05, 0.18, 0.02], "brass_metal"), Mat4::from_translation(Vec3::new(0.39, 1.02, 0.06))),
        ("brass_metal".into(), primitive_box("lever", [0.13, 0.025, 0.04], "brass_metal"), Mat4::from_translation(Vec3::new(0.34, 1.02, 0.09))),
        ("iron_dark".into(), primitive_cylinder("hinge_top", 0.018, 0.12, 8, "iron_dark"), Mat4::from_translation(Vec3::new(-0.48, 1.82, 0.06))),
        ("iron_dark".into(), primitive_cylinder("hinge_bot", 0.018, 0.12, 8, "iron_dark"), Mat4::from_translation(Vec3::new(-0.48, 0.42, 0.06))),
    ]), vec!["hinge_left", "handle_pivot"]);

    // 10 Detailed Window with CSG opening, stone sill, cornice, frame, mullions, glass & louvered shutters!
    let win_wall = primitive_box("win_wall", [2.6, 2.6, 0.24], "plaster_cream");
    let win_cut = primitive_box("win_cut", [1.14, 1.44, 0.60], "plaster_cream");
    let win_wall_open = boolean_csg("win_wall_open", &win_wall, &win_cut, CsgOp::Difference, "plaster_cream")?;
    let mut win_parts = vec![
        ("plaster_cream".into(), win_wall_open, Mat4::from_translation(Vec3::new(0.0, 1.3, 0.0))),
        // Stone sill (davanzale) & top molded cornice
        ("stone_graniglia".into(), beveled_box("sill", [1.36, 0.10, 0.38], 0.015, 1, "stone_graniglia"), Mat4::from_translation(Vec3::new(0.0, 0.54, 0.05))),
        ("stone_graniglia".into(), beveled_box("cornice", [1.44, 0.14, 0.40], 0.02, 2, "stone_graniglia"), Mat4::from_translation(Vec3::new(0.0, 2.09, 0.06))),
        // Wooden frame & cross mullions
        ("wood_walnut".into(), primitive_box("fr_l", [0.07, 1.44, 0.14], "wood_walnut"), Mat4::from_translation(Vec3::new(-0.54, 1.30, 0.0))),
        ("wood_walnut".into(), primitive_box("fr_r", [0.07, 1.44, 0.14], "wood_walnut"), Mat4::from_translation(Vec3::new(0.54, 1.30, 0.0))),
        ("wood_walnut".into(), primitive_box("fr_t", [1.14, 0.07, 0.14], "wood_walnut"), Mat4::from_translation(Vec3::new(0.0, 1.99, 0.0))),
        ("wood_walnut".into(), primitive_box("fr_b", [1.14, 0.07, 0.14], "wood_walnut"), Mat4::from_translation(Vec3::new(0.0, 0.61, 0.0))),
        ("wood_walnut".into(), primitive_box("mullion_v", [0.045, 1.34, 0.08], "wood_walnut"), Mat4::from_translation(Vec3::new(0.0, 1.30, 0.0))),
        ("wood_walnut".into(), primitive_box("mullion_h", [1.04, 0.045, 0.08], "wood_walnut"), Mat4::from_translation(Vec3::new(0.0, 1.35, 0.0))),
        // Recessed glass pane
        ("glass_tinted".into(), primitive_box("glass", [1.02, 1.34, 0.02], "glass_tinted"), Mat4::from_translation(Vec3::new(0.0, 1.30, -0.01))),
    ];
    // Left & right Sicilian louvered shutters (persiane) with individual slats
    for sx in [-0.88f32, 0.88] {
        win_parts.push(("shutter_green".into(), primitive_box("sh_frame_l", [0.05, 1.42, 0.045], "shutter_green"), Mat4::from_translation(Vec3::new(sx - 0.25, 1.30, 0.15))));
        win_parts.push(("shutter_green".into(), primitive_box("sh_frame_r", [0.05, 1.42, 0.045], "shutter_green"), Mat4::from_translation(Vec3::new(sx + 0.25, 1.30, 0.15))));
        for slat in 0..9 {
            win_parts.push(("shutter_green".into(), primitive_box("slat", [0.46, 0.08, 0.03], "shutter_green"), Mat4::from_translation(Vec3::new(sx, 0.72 + slat as f32 * 0.14, 0.15))));
        }
    }
    push("10_window_shutters", "Architecture", group_by_material("vs10", &win_parts), vec!["center", "shutter_l", "shutter_r"]);

    // 11 Detailed Palermo Balcony (molded slab + 3 corbel brackets + 4 corner posts + 13 balusters + handrail + French access door!)
    let mut balc_parts = vec![
        ("concrete".into(), beveled_box("slab", [2.8, 0.20, 1.2], 0.025, 2, "concrete"), Mat4::from_translation(Vec3::new(0.0, 0.10, 0.60))),
        // 3 Decorative stone corbel brackets (ancoraggio)
        ("stone_graniglia".into(), primitive_box("corbel_l", [0.18, 0.34, 0.90], "stone_graniglia"), Mat4::from_translation(Vec3::new(-1.10, -0.15, 0.45))),
        ("stone_graniglia".into(), primitive_box("corbel_c", [0.18, 0.34, 0.90], "stone_graniglia"), Mat4::from_translation(Vec3::new(0.0, -0.15, 0.45))),
        ("stone_graniglia".into(), primitive_box("corbel_r", [0.18, 0.34, 0.90], "stone_graniglia"), Mat4::from_translation(Vec3::new(1.10, -0.15, 0.45))),
        // Top & bottom iron handrails (corrimano)
        ("iron_dark".into(), primitive_box("handrail_f", [2.76, 0.05, 0.06], "iron_dark"), Mat4::from_translation(Vec3::new(0.0, 1.15, 1.16))),
        ("iron_dark".into(), primitive_box("botrail_f", [2.76, 0.04, 0.04], "iron_dark"), Mat4::from_translation(Vec3::new(0.0, 0.28, 1.16))),
        ("iron_dark".into(), primitive_box("handrail_l", [0.06, 0.05, 1.16], "iron_dark"), Mat4::from_translation(Vec3::new(-1.35, 1.15, 0.58))),
        ("iron_dark".into(), primitive_box("handrail_r", [0.06, 0.05, 1.16], "iron_dark"), Mat4::from_translation(Vec3::new(1.35, 1.15, 0.58))),
        // French balcony access door in rear wall
        ("plaster_cream".into(), primitive_box("rear_wall", [3.0, 2.8, 0.20], "plaster_cream"), Mat4::from_translation(Vec3::new(0.0, 1.40, -0.10))),
        ("wood_walnut".into(), primitive_box("access_frame", [1.30, 2.30, 0.14], "wood_walnut"), Mat4::from_translation(Vec3::new(0.0, 1.35, 0.03))),
        ("glass_tinted".into(), primitive_box("access_glass", [1.08, 1.90, 0.04], "glass_tinted"), Mat4::from_translation(Vec3::new(0.0, 1.42, 0.05))),
    ];
    // 4 Corner posts (montanti) + 13 vertical balusters (elementi verticali)
    for px in [-1.35f32, 1.35] {
        for pz in [0.08f32, 1.16] {
            balc_parts.push(("iron_dark".into(), primitive_box("post", [0.06, 0.98, 0.06], "iron_dark"), Mat4::from_translation(Vec3::new(px, 0.68, pz))));
        }
    }
    for i in 0..13 {
        let bx = -1.20 + i as f32 * 0.20;
        balc_parts.push(("iron_dark".into(), primitive_cylinder("baluster", 0.014, 0.88, 6, "iron_dark"), Mat4::from_translation(Vec3::new(bx, 0.72, 1.16))));
    }
    push("11_balcony_railing", "Architecture", group_by_material("vs11", &balc_parts), vec!["wall_anchor", "access_door"]);

    // 12 Staircase with concrete steps + ceramic treads + iron handrail
    let mut stair_parts = Vec::new();
    for s in 0..10 {
        stair_parts.push(("concrete".into(), primitive_box("step", [1.4, 0.16, 0.30], "concrete"), Mat4::from_translation(Vec3::new(0.0, 0.08 + s as f32 * 0.18, s as f32 * 0.30))));
        stair_parts.push(("ceramic_maiolica".into(), primitive_box("tread", [1.42, 0.025, 0.32], "ceramic_maiolica"), Mat4::from_translation(Vec3::new(0.0, 0.175 + s as f32 * 0.18, s as f32 * 0.30))));
        stair_parts.push(("iron_dark".into(), primitive_cylinder("st_post", 0.02, 0.95, 6, "iron_dark"), Mat4::from_translation(Vec3::new(0.66, 0.62 + s as f32 * 0.18, s as f32 * 0.30))));
    }
    push("12_staircase", "Architecture", group_by_material("vs12", &stair_parts), vec!["bottom", "top"]);

    // 13-16 Hierarchical Multi-Material Buildings
    push("13_shop_storefront", "Architecture", BuildingHierarchyRoot::generate("vs_13_shop", 6.0, 5.0, 1, 3.6, false).build_material_parts(), vec!["entrance"]);
    push("14_multistory_building", "Architecture", BuildingHierarchyRoot::generate("vs_14_multistory", 10.0, 8.0, 4, 3.2, false).build_material_parts(), vec!["origin"]);
    let mut irreg_parts = BuildingHierarchyRoot::generate("wing_a", 8.0, 6.0, 3, 3.2, false).build_material_parts();
    for (mat, mut m) in BuildingHierarchyRoot::generate("wing_b", 5.0, 7.0, 2, 3.2, false).build_material_parts() {
        for v in &mut m.vertices {
            v.position[0] += 5.5;
            v.position[2] += 2.0;
        }
        m.recalculate_bounds();
        irreg_parts.push((mat, m));
    }
    push("15_irregular_building", "Architecture", irreg_parts, vec!["origin"]);
    push("16_apartment_interior", "Architecture", BuildingHierarchyRoot::generate("vs_16_apartment_interior", 9.0, 7.0, 2, 3.2, true).build_material_parts(), vec!["origin"]);

    // 17 Curved Road with Asphalt, Curbs, Sidewalks & White Dashed Lane Markings
    let (curved_road, _) = build_curved_road_with_sidewalks(
        "vs_17_curved_road",
        &[Vec3::new(-12.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 5.0), Vec3::new(12.0, 0.0, 0.0)],
        12,
        &RoadCrossSection::default(),
    );
    let mut road17_parts = vec![("asphalt_road".into(), curved_road, Mat4::IDENTITY)];
    for i in 0..8 {
        let t = (i as f32 + 0.5) / 8.0;
        let u = 1.0 - t;
        let p = Vec3::new(-12.0, 0.0, 0.0) * (u * u) + Vec3::new(0.0, 0.0, 5.0) * (2.0 * u * t) + Vec3::new(12.0, 0.0, 0.0) * (t * t);
        road17_parts.push(("road_marking_white".into(), primitive_box("dash", [1.1, 0.02, 0.16], "road_marking_white"), Mat4::from_translation(p + Vec3::Y * 0.05)));
    }
    push("17_curved_road", "Infrastructure", group_by_material("vs17", &road17_parts), vec!["start", "end"]);

    // 18 Detailed 4-Way Intersection with Crosswalk Zebra Stripes & Corner Sidewalks
    let mut inter_parts = vec![
        ("asphalt_road".into(), primitive_box("ns", [7.2, 0.08, 22.0], "asphalt_road"), Mat4::IDENTITY),
        ("asphalt_road".into(), primitive_box("ew", [22.0, 0.08, 7.2], "asphalt_road"), Mat4::IDENTITY),
    ];
    for sx in [-1.0f32, 1.0] {
        for sz in [-1.0f32, 1.0] {
            inter_parts.push(("concrete".into(), primitive_box("corner_sw", [6.6, 0.18, 6.6], "concrete"), Mat4::from_translation(Vec3::new(sx * 7.2, 0.09, sz * 7.2))));
        }
    }
    for stripe in -2..=2 {
        let off = stripe as f32 * 1.25;
        inter_parts.push(("road_marking_white".into(), primitive_box("cw_n", [0.55, 0.02, 2.2], "road_marking_white"), Mat4::from_translation(Vec3::new(off, 0.05, 5.2))));
        inter_parts.push(("road_marking_white".into(), primitive_box("cw_s", [0.55, 0.02, 2.2], "road_marking_white"), Mat4::from_translation(Vec3::new(off, 0.05, -5.2))));
        inter_parts.push(("road_marking_white".into(), primitive_box("cw_e", [2.2, 0.02, 0.55], "road_marking_white"), Mat4::from_translation(Vec3::new(5.2, 0.05, off))));
        inter_parts.push(("road_marking_white".into(), primitive_box("cw_w", [2.2, 0.02, 0.55], "road_marking_white"), Mat4::from_translation(Vec3::new(-5.2, 0.05, off))));
    }
    push("18_road_intersection", "Infrastructure", group_by_material("vs18", &inter_parts), vec!["center"]);

    // 19 Sidewalk Step & Curb
    push("19_sidewalk_step", "Infrastructure", group_by_material("vs19", &[
        ("asphalt_road".into(), primitive_box("road", [4.0, 0.08, 6.0], "asphalt_road"), Mat4::from_translation(Vec3::new(-2.0, 0.0, 0.0))),
        ("stone_graniglia".into(), beveled_box("curb", [0.24, 0.16, 6.0], 0.02, 1, "stone_graniglia"), Mat4::from_translation(Vec3::new(0.12, 0.08, 0.0))),
        ("concrete".into(), primitive_box("walk", [2.5, 0.16, 6.0], "concrete"), Mat4::from_translation(Vec3::new(1.49, 0.08, 0.0))),
    ]), vec!["curb_edge"]);

    // 20 Urban Block (2 differentiated buildings + paved plaza)
    let mut blk_parts = Vec::new();
    for (mat, mut m) in BuildingHierarchyRoot::generate("blk_b1", 8.0, 7.0, 3, 3.2, false).build_material_parts() {
        for v in &mut m.vertices { v.position[0] -= 5.2; v.position[1] += 0.16; v.position[2] -= 4.5; }
        m.recalculate_bounds();
        blk_parts.push((mat, m));
    }
    for (mat, mut m) in BuildingHierarchyRoot::generate("blk_b2", 8.0, 7.0, 4, 3.2, false).build_material_parts() {
        for v in &mut m.vertices { v.position[0] += 5.2; v.position[1] += 0.16; v.position[2] -= 4.5; }
        m.recalculate_bounds();
        blk_parts.push((mat, m));
    }
    blk_parts.push(("stone_graniglia".into(), primitive_box("plaza", [22.0, 0.16, 18.0], "stone_graniglia")));
    push("20_urban_block", "Infrastructure", blk_parts, vec!["center"]);

    Ok(out)
}
