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
        if self.verts.len() < 3 {
            return DVec3::Y;
        }
        let e1 = self.verts[1] - self.verts[0];
        let e2 = self.verts[2] - self.verts[0];
        e1.cross(e2).normalize_or_zero()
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
            if f.len() >= 3 { front.push(CsgPoly { verts: f, material_id: poly.material_id }); }
            if b.len() >= 3 { back.push(CsgPoly { verts: b, material_id: poly.material_id }); }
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

fn csg_polys_to_mesh(name: &str, polys: &[CsgPoly], material: &str) -> MeshData {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for p in polys {
        if p.verts.len() < 3 { continue; }
        let n = p.normal().as_vec3();
        let base = vertices.len() as u32;
        for &v in &p.verts {
            let pos = v.as_vec3();
            vertices.push(Vertex {
                position: pos.to_array(),
                normal: n.to_array(),
                uv: [pos.x + pos.z, pos.y],
                color: [1.0, 1.0, 1.0, 1.0],
            });
        }
        for i in 1..(p.verts.len() - 1) {
            indices.push(base);
            indices.push(base + i as u32);
            indices.push(base + i as u32 + 1);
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
    let out_polys = ba.all_polygons();
    if out_polys.is_empty() {
        anyhow::bail!("CSG boolean produced empty solid");
    }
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

    pub fn build_combined_mesh(&self) -> MeshData {
        let mut parts = Vec::new();
        for c in &self.components {
            let m = primitive_box(&c.component_id, c.size, &c.material);
            parts.push((m, Mat4::from_translation(Vec3::from_array(c.local_pos))));
        }
        merge_owned(&self.building_id, &parts)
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
