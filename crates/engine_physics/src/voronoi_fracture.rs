//! True 3D Convex Polyhedral Voronoi Mesh Fracture & Hierarchical Geometry Collection (`engine_physics::voronoi_fracture`) — §6, §7, §8, §11.

use engine_core::mesh::{MeshData, Vertex};
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolyhedralShard {
    pub shard_id: u32,
    pub mesh: MeshData,
    pub center_of_mass: Vec3,
    pub volume_m3: f32,
    pub mass_kg: f32,
    pub bound_radius: f32,
}

/// Clips a convex polygon (CCW vertex list) against half-space `dot(n, p) <= d` (Sutherland-Hodgman).
fn clip_poly_halfspace(poly: &[Vec3], n: Vec3, d: f32) -> Vec<Vec3> {
    if poly.len() < 3 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(poly.len() + 1);
    let len = poly.len();
    for i in 0..len {
        let a = poly[i];
        let b = poly[(i + 1) % len];
        let da = n.dot(a) - d;
        let db = n.dot(b) - d;
        let in_a = da <= 1e-5;
        let in_b = db <= 1e-5;
        if in_a {
            out.push(a);
            if !in_b {
                let t = (da / (da - db)).clamp(0.0, 1.0);
                out.push(a.lerp(b, t));
            }
        } else if in_b {
            let t = (da / (da - db)).clamp(0.0, 1.0);
            out.push(a.lerp(b, t));
        }
    }
    out
}

/// Convex polyhedron represented by outward-facing polygonal faces, clipped against half-spaces.
fn clip_convex_cell(faces: &mut Vec<(Vec3, Vec<Vec3>)>, n: Vec3, d: f32) {
    let mut next_faces = Vec::with_capacity(faces.len() + 1);
    let mut cap_edges: Vec<(Vec3, Vec3)> = Vec::new();

    for (fnorm, fverts) in faces.drain(..) {
        let clipped = clip_poly_halfspace(&fverts, n, d);
        if clipped.len() >= 3 {
            for i in 0..clipped.len() {
                let a = clipped[i];
                let b = clipped[(i + 1) % clipped.len()];
                if (n.dot(a) - d).abs() < 2e-4
                    && (n.dot(b) - d).abs() < 2e-4
                    && a.distance_squared(b) > 1e-8
                {
                    cap_edges.push((b, a));
                }
            }
            next_faces.push((fnorm, clipped));
        }
    }

    // Build cap face on the clipping plane if intersection occurred
    if cap_edges.len() >= 3 {
        let mut ordered = vec![cap_edges[0].0, cap_edges[0].1];
        let mut used = vec![false; cap_edges.len()];
        used[0] = true;
        for _ in 0..cap_edges.len() {
            let tail = *ordered.last().unwrap();
            if let Some((idx, (_, next_v))) = cap_edges
                .iter()
                .enumerate()
                .find(|(j, (s, _))| !used[*j] && s.distance_squared(tail) < 1e-6)
            {
                used[idx] = true;
                if next_v.distance_squared(ordered[0]) > 1e-6 {
                    ordered.push(*next_v);
                }
            } else {
                break;
            }
        }
        if ordered.len() >= 3 {
            next_faces.push((n, ordered));
        }
    }
    *faces = next_faces;
}

fn initial_box_faces(h: Vec3) -> Vec<(Vec3, Vec<Vec3>)> {
    let (x, y, z) = (h.x, h.y, h.z);
    vec![
        (
            Vec3::X,
            vec![
                Vec3::new(x, -y, -z),
                Vec3::new(x, y, -z),
                Vec3::new(x, y, z),
                Vec3::new(x, -y, z),
            ],
        ),
        (
            -Vec3::X,
            vec![
                Vec3::new(-x, -y, z),
                Vec3::new(-x, y, z),
                Vec3::new(-x, y, -z),
                Vec3::new(-x, -y, -z),
            ],
        ),
        (
            Vec3::Y,
            vec![
                Vec3::new(-x, y, -z),
                Vec3::new(-x, y, z),
                Vec3::new(x, y, z),
                Vec3::new(x, y, -z),
            ],
        ),
        (
            -Vec3::Y,
            vec![
                Vec3::new(-x, -y, z),
                Vec3::new(-x, -y, -z),
                Vec3::new(x, -y, -z),
                Vec3::new(x, -y, z),
            ],
        ),
        (
            Vec3::Z,
            vec![
                Vec3::new(-x, -y, z),
                Vec3::new(x, -y, z),
                Vec3::new(x, y, z),
                Vec3::new(-x, y, z),
            ],
        ),
        (
            -Vec3::Z,
            vec![
                Vec3::new(x, -y, -z),
                Vec3::new(-x, -y, -z),
                Vec3::new(-x, y, -z),
                Vec3::new(x, y, -z),
            ],
        ),
    ]
}

/// Generates true 3D convex polyhedral Voronoi fracture shards from a box AABB and impact-biased seeds.
pub fn voronoi_fracture_box(
    half_extents: Vec3,
    seeds: &[Vec3],
    density_kg_m3: f32,
) -> Vec<PolyhedralShard> {
    let h = half_extents.abs().max(Vec3::splat(0.02));
    let mut shards = Vec::with_capacity(seeds.len());
    for (idx, &seed_i) in seeds.iter().enumerate() {
        let mut faces = initial_box_faces(h);
        for (j, &seed_j) in seeds.iter().enumerate() {
            if idx == j {
                continue;
            }
            let diff = seed_j - seed_i;
            let len = diff.length();
            if len < 1e-4 {
                continue;
            }
            let n = diff / len;
            let mid = (seed_i + seed_j) * 0.5;
            let d = n.dot(mid);
            clip_convex_cell(&mut faces, n, d);
            if faces.len() < 4 {
                break;
            }
        }
        if faces.len() < 4 {
            continue;
        }

        // Compute centroid and build local-centered MeshData
        let mut pts = Vec::new();
        for (_, fverts) in &faces {
            pts.extend_from_slice(fverts);
        }
        if pts.is_empty() {
            continue;
        }
        let com = pts.iter().copied().sum::<Vec3>() / pts.len() as f32;

        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        let mut vol_acc = 0.0_f32;
        let mut max_r = 0.01_f32;

        for (fnorm, fverts) in &faces {
            if fverts.len() < 3 {
                continue;
            }
            let base = vertices.len() as u32;
            for &p in fverts {
                let lp = p - com;
                max_r = max_r.max(lp.length());
                vertices.push(Vertex {
                    position: lp.to_array(),
                    normal: fnorm.to_array(),
                    uv: [lp.x * 0.5 + 0.5, lp.y * 0.5 + 0.5],
                    color: [1.0, 1.0, 1.0, 1.0],
                });
            }
            for k in 1..(fverts.len() - 1) {
                let p0 = fverts[0] - com;
                let p1 = fverts[k] - com;
                let p2 = fverts[k + 1] - com;
                vol_acc += p0.dot(p1.cross(p2)) / 6.0;
                indices.push(base);
                indices.push(base + k as u32);
                indices.push(base + k as u32 + 1);
            }
        }
        let vol = vol_acc.abs();
        if vol < 1e-6 || indices.is_empty() {
            continue;
        }
        shards.push(PolyhedralShard {
            shard_id: idx as u32,
            mesh: MeshData::new(format!("VoronoiShard_{idx}"), vertices, indices),
            center_of_mass: com,
            volume_m3: vol,
            mass_kg: (vol * density_kg_m3).max(0.05),
            bound_radius: max_r,
        });
    }
    shards
}

/// Hierarchical Geometry Collection Cluster: keeps hundreds of shards aggregated as 1 rigid body until fractured (§7).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClusterBond {
    pub shard_a: u32,
    pub shard_b: u32,
    pub strength_n: f32,
    pub broken: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeometryCollection {
    pub shards: Vec<PolyhedralShard>,
    pub bonds: Vec<ClusterBond>,
    pub detached_shards: Vec<u32>,
}

impl GeometryCollection {
    pub fn from_shards(shards: Vec<PolyhedralShard>, default_bond_strength_n: f32) -> Self {
        let mut bonds = Vec::new();
        for i in 0..shards.len() {
            for j in (i + 1)..shards.len() {
                let d = shards[i].center_of_mass.distance(shards[j].center_of_mass);
                if d <= (shards[i].bound_radius + shards[j].bound_radius) * 1.15 {
                    bonds.push(ClusterBond {
                        shard_a: shards[i].shard_id,
                        shard_b: shards[j].shard_id,
                        strength_n: default_bond_strength_n,
                        broken: false,
                    });
                }
            }
        }
        Self {
            shards,
            bonds,
            detached_shards: Vec::new(),
        }
    }

    /// Applies an impact impulse at `local_pos`, breaking nearby bonds and returning newly detached shard IDs.
    pub fn apply_impact(&mut self, local_pos: Vec3, impulse_n: f32, radius_m: f32) -> Vec<u32> {
        let mut newly_detached = Vec::new();
        let shard_pos: std::collections::HashMap<u32, Vec3> = self
            .shards
            .iter()
            .map(|s| (s.shard_id, s.center_of_mass))
            .collect();

        for b in &mut self.bonds {
            if b.broken {
                continue;
            }
            if let (Some(&pa), Some(&pb)) = (shard_pos.get(&b.shard_a), shard_pos.get(&b.shard_b)) {
                let mid = (pa + pb) * 0.5;
                let dist = mid.distance(local_pos);
                if dist <= radius_m {
                    let falloff = 1.0 - (dist / radius_m.max(0.01));
                    if impulse_n * falloff >= b.strength_n {
                        b.broken = true;
                    }
                }
            }
        }

        // Any shard with 0 unbroken bonds detaches into an independent dynamic rigid body
        for s in &self.shards {
            if self.detached_shards.contains(&s.shard_id) {
                continue;
            }
            let has_intact = self
                .bonds
                .iter()
                .any(|b| !b.broken && (b.shard_a == s.shard_id || b.shard_b == s.shard_id));
            if !has_intact {
                self.detached_shards.push(s.shard_id);
                newly_detached.push(s.shard_id);
            }
        }
        newly_detached
    }
}
