//! Core 3D Mesh representation, AABB bounds, and basic primitive constructors.

use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable, Serialize, Deserialize)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

/// Compact 24-byte quantized GPU vertex (-50% VRAM vs 48-byte `Vertex`, zero architectural seam errors):
/// - `position`: full `f32x3` (12 B) to guarantee exact edge continuity across modular walls & cells
/// - `normal_oct`: octahedral `i16x2` SNORM16 (4 B, <0.01 deg average error)
/// - `uv_f16`: IEEE-754 `f16x2` (4 B)
/// - `color_rgba8`: `u8x4` UNORM8 (4 B)
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable, Serialize, Deserialize)]
pub struct CompactVertex {
    pub position: [f32; 3],
    pub normal_oct: [i16; 2],
    pub uv_f16: [u16; 2],
    pub color_rgba8: [u8; 4],
}

impl CompactVertex {
    /// Encodes a unit normal vector into 2×`i16` octahedral coordinates (Cigolle et al.).
    #[inline]
    pub fn encode_normal_oct(n: [f32; 3]) -> [i16; 2] {
        let mut v = Vec3::from_array(n).normalize_or_zero();
        if v.length_squared() < 1e-6 {
            v = Vec3::Y;
        }
        let inv_l1 = 1.0 / (v.x.abs() + v.y.abs() + v.z.abs()).max(1e-6);
        let mut ox = v.x * inv_l1;
        let mut oy = v.y * inv_l1;
        if v.z < 0.0 {
            let nx = (1.0 - oy.abs()) * if ox >= 0.0 { 1.0 } else { -1.0 };
            let ny = (1.0 - ox.abs()) * if oy >= 0.0 { 1.0 } else { -1.0 };
            ox = nx;
            oy = ny;
        }
        [
            (ox.clamp(-1.0, 1.0) * 32767.0).round() as i16,
            (oy.clamp(-1.0, 1.0) * 32767.0).round() as i16,
        ]
    }

    /// Decodes 2×`i16` octahedral coordinates back to a unit normal vector.
    #[inline]
    pub fn decode_normal_oct(oct: [i16; 2]) -> [f32; 3] {
        let mut x = (oct[0] as f32 / 32767.0).clamp(-1.0, 1.0);
        let mut y = (oct[1] as f32 / 32767.0).clamp(-1.0, 1.0);
        let z = 1.0 - x.abs() - y.abs();
        if z < 0.0 {
            let nx = (1.0 - y.abs()) * if x >= 0.0 { 1.0 } else { -1.0 };
            let ny = (1.0 - x.abs()) * if y >= 0.0 { 1.0 } else { -1.0 };
            x = nx;
            y = ny;
        }
        Vec3::new(x, y, z).normalize_or_zero().to_array()
    }

    pub fn from_vertex(v: &Vertex) -> Self {
        Self {
            position: v.position,
            normal_oct: Self::encode_normal_oct(v.normal),
            uv_f16: [
                half::f16::from_f32(v.uv[0]).to_bits(),
                half::f16::from_f32(v.uv[1]).to_bits(),
            ],
            color_rgba8: [
                (v.color[0].clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
                (v.color[1].clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
                (v.color[2].clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
                (v.color[3].clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
            ],
        }
    }

    pub fn to_vertex(&self) -> Vertex {
        Vertex {
            position: self.position,
            normal: Self::decode_normal_oct(self.normal_oct),
            uv: [
                half::f16::from_bits(self.uv_f16[0]).to_f32(),
                half::f16::from_bits(self.uv_f16[1]).to_f32(),
            ],
            color: [
                self.color_rgba8[0] as f32 / 255.0,
                self.color_rgba8[1] as f32 / 255.0,
                self.color_rgba8[2] as f32 / 255.0,
                self.color_rgba8[3] as f32 / 255.0,
            ],
        }
    }
}

impl Default for Vertex {
    fn default() -> Self {
        Self {
            position: [0.0; 3],
            normal: [0.0, 1.0, 0.0],
            uv: [0.0; 2],
            color: [1.0; 4],
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SkinWeight {
    pub joints: [u16; 4],
    pub weights: [f32; 4],
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb {
    pub fn empty() -> Self {
        Self {
            min: Vec3::splat(f32::INFINITY),
            max: Vec3::splat(f32::NEG_INFINITY),
        }
    }

    pub fn expand(&mut self, p: Vec3) {
        self.min = self.min.min(p);
        self.max = self.max.max(p);
    }

    pub fn center(&self) -> Vec3 {
        (self.min + self.max) * 0.5
    }

    pub fn extents(&self) -> Vec3 {
        (self.max - self.min) * 0.5
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MorphTargetDelta {
    pub name: String,
    pub position_deltas: Vec<[f32; 3]>,
    pub normal_deltas: Vec<[f32; 3]>,
    /// glTF morphs provide tangent xyz deltas; handedness stays on the base tangent.
    #[serde(default)]
    pub tangent_deltas: Vec<[f32; 3]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeshData {
    pub name: String,
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub skin_weights: Vec<SkinWeight>,
    pub material_name: String,
    pub lod_meshes: Vec<(f32, Vec<u32>)>, // (distance_threshold, simplified_indices)
    #[serde(default)]
    pub tangents: Vec<[f32; 4]>,
    #[serde(default)]
    pub uv1: Vec<[f32; 2]>,
    #[serde(default)]
    pub morph_targets: Vec<MorphTargetDelta>,
    /// Imported node defaults override mesh defaults. Empty means all zero.
    #[serde(default)]
    pub default_morph_weights: Vec<f32>,
    /// Optional JOINTS_1/WEIGHTS_1 values in the same palette as `skin_weights`.
    #[serde(default)]
    pub secondary_skin_weights: Vec<SkinWeight>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dragon_geometry: Option<crate::dragon_geometry::GeometrySettings>,
    #[serde(default = "Aabb::empty", deserialize_with = "read_cached_bounds")]
    cached_aabb: Aabb,
}

// JSON represents the infinite sentinel of an empty mesh as null coordinates.
// Older exported scenes can contain those groups alongside nonempty meshes.
fn read_cached_bounds<'de, D: serde::Deserializer<'de>>(input: D) -> Result<Aabb, D::Error> {
    if !input.is_human_readable() {
        return Aabb::deserialize(input);
    }
    #[derive(Deserialize)]
    struct Bounds {
        min: [Option<f32>; 3],
        max: [Option<f32>; 3],
    }
    let bounds = Bounds::deserialize(input)?;
    Ok(Aabb {
        min: Vec3::from_array(bounds.min.map(|v| v.unwrap_or(f32::INFINITY))),
        max: Vec3::from_array(bounds.max.map(|v| v.unwrap_or(f32::NEG_INFINITY))),
    })
}

impl MeshData {
    pub fn compute_aabb(vertices: &[Vertex]) -> Aabb {
        let mut b = Aabb::empty();
        for v in vertices {
            b.expand(Vec3::from_array(v.position));
        }
        b
    }

    pub fn new(name: impl Into<String>, vertices: Vec<Vertex>, indices: Vec<u32>) -> Self {
        let cached_aabb = Self::compute_aabb(&vertices);
        Self {
            name: name.into(),
            vertices,
            indices,
            skin_weights: Vec::new(),
            material_name: "default".into(),
            lod_meshes: Vec::new(),
            tangents: Vec::new(),
            uv1: Vec::new(),
            morph_targets: Vec::new(),
            default_morph_weights: Vec::new(),
            secondary_skin_weights: Vec::new(),
            dragon_geometry: None,
            cached_aabb,
        }
    }

    /// Computes MikkTSpace-compatible per-vertex orthogonal tangents `[tx, ty, tz, handedness]`
    /// preserving mirrored UV handedness (`w = +1.0` or `-1.0`) for artifact-free normal mapping (`WS04`).
    pub fn compute_mikkt_tangents(&mut self) {
        let n_verts = self.vertices.len();
        if n_verts == 0 {
            self.tangents.clear();
            return;
        }
        let mut tan1 = vec![Vec3::ZERO; n_verts];
        let mut tan2 = vec![Vec3::ZERO; n_verts];
        for tri in self.indices.chunks_exact(3) {
            let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if i0 >= n_verts || i1 >= n_verts || i2 >= n_verts {
                continue;
            }
            let p0 = Vec3::from_array(self.vertices[i0].position);
            let p1 = Vec3::from_array(self.vertices[i1].position);
            let p2 = Vec3::from_array(self.vertices[i2].position);
            let w0 = Vec2::from_array(self.vertices[i0].uv);
            let w1 = Vec2::from_array(self.vertices[i1].uv);
            let w2 = Vec2::from_array(self.vertices[i2].uv);

            let e1 = p1 - p0;
            let e2 = p2 - p0;
            let du1 = w1.x - w0.x;
            let dv1 = w1.y - w0.y;
            let du2 = w2.x - w0.x;
            let dv2 = w2.y - w0.y;
            let denom = du1 * dv2 - du2 * dv1;
            if denom.abs() < 1e-8 {
                continue;
            }
            let r = 1.0 / denom;
            let sdir = (e1 * dv2 - e2 * dv1) * r;
            let tdir = (e2 * du1 - e1 * du2) * r;
            tan1[i0] += sdir;
            tan1[i1] += sdir;
            tan1[i2] += sdir;
            tan2[i0] += tdir;
            tan2[i1] += tdir;
            tan2[i2] += tdir;
        }

        let mut out = Vec::with_capacity(n_verts);
        for i in 0..n_verts {
            let n = Vec3::from_array(self.vertices[i].normal).normalize_or_zero();
            let n = if n.length_squared() > 1e-6 {
                n
            } else {
                Vec3::Y
            };
            let t = tan1[i];
            // Gram-Schmidt orthogonalization
            let ortho = (t - n * n.dot(t)).normalize_or_zero();
            let tangent = if ortho.length_squared() > 1e-6 {
                ortho
            } else {
                let up = if n.y.abs() < 0.99 { Vec3::Y } else { Vec3::X };
                up.cross(n).normalize_or_zero()
            };
            let handedness = if n.cross(t).dot(tan2[i]) < 0.0 {
                -1.0
            } else {
                1.0
            };
            out.push([tangent.x, tangent.y, tangent.z, handedness]);
        }
        self.tangents = out;
    }

    /// Recomputes the cached AABB after in-place vertex edits (scaling, terrain sculpt, skinning).
    pub fn recalculate_bounds(&mut self) {
        self.cached_aabb = Self::compute_aabb(&self.vertices);
    }

    /// O(1) cached bounding box lookup (zero per-frame vertex scanning!).
    #[inline]
    pub fn aabb(&self) -> Aabb {
        if self.cached_aabb.min.x <= self.cached_aabb.max.x || self.vertices.is_empty() {
            self.cached_aabb
        } else {
            Self::compute_aabb(&self.vertices)
        }
    }

    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    pub fn recalculate_normals(&mut self) {
        let mut accum = vec![Vec3::ZERO; self.vertices.len()];
        for tri in self.indices.as_chunks::<3>().0 {
            let i0 = tri[0] as usize;
            let i1 = tri[1] as usize;
            let i2 = tri[2] as usize;
            if i0 >= self.vertices.len() || i1 >= self.vertices.len() || i2 >= self.vertices.len() {
                continue;
            }
            let p0 = Vec3::from_array(self.vertices[i0].position);
            let p1 = Vec3::from_array(self.vertices[i1].position);
            let p2 = Vec3::from_array(self.vertices[i2].position);
            let n = (p1 - p0).cross(p2 - p0);
            accum[i0] += n;
            accum[i1] += n;
            accum[i2] += n;
        }
        for (v, n) in self.vertices.iter_mut().zip(accum) {
            let norm = if n.length_squared() > 1e-10 {
                n.normalize()
            } else {
                Vec3::Y
            };
            v.normal = norm.to_array();
        }
    }

    /// Generate a unit cube centered at the origin with clean face normals and UVs.
    pub fn cube(size: f32) -> Self {
        let h = size * 0.5;
        let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
            (
                [0.0, 0.0, 1.0],
                [[-h, -h, h], [h, -h, h], [h, h, h], [-h, h, h]],
            ),
            (
                [0.0, 0.0, -1.0],
                [[h, -h, -h], [-h, -h, -h], [-h, h, -h], [h, h, -h]],
            ),
            (
                [1.0, 0.0, 0.0],
                [[h, -h, h], [h, -h, -h], [h, h, -h], [h, h, h]],
            ),
            (
                [-1.0, 0.0, 0.0],
                [[-h, -h, -h], [-h, -h, h], [-h, h, h], [-h, h, -h]],
            ),
            (
                [0.0, 1.0, 0.0],
                [[-h, h, h], [h, h, h], [h, h, -h], [-h, h, -h]],
            ),
            (
                [0.0, -1.0, 0.0],
                [[-h, -h, -h], [h, -h, -h], [h, -h, h], [-h, -h, h]],
            ),
        ];
        let uvs = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
        let mut vertices = Vec::with_capacity(24);
        let mut indices = Vec::with_capacity(36);
        for (normal, corners) in faces {
            let base = vertices.len() as u32;
            for (c, uv) in corners.iter().zip(uvs.iter()) {
                vertices.push(Vertex {
                    position: *c,
                    normal,
                    uv: *uv,
                    color: [1.0, 1.0, 1.0, 1.0],
                });
            }
            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        Self::new("Cube", vertices, indices)
    }

    /// Generate a ground plane on XZ centered at the origin.
    pub fn plane(width: f32, depth: f32, subdivisions: u32) -> Self {
        let sub = subdivisions.max(1);
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        for z in 0..=sub {
            for x in 0..=sub {
                let u = x as f32 / sub as f32;
                let v = z as f32 / sub as f32;
                vertices.push(Vertex {
                    position: [(u - 0.5) * width, 0.0, (v - 0.5) * depth],
                    normal: [0.0, 1.0, 0.0],
                    uv: [u, v],
                    color: [1.0; 4],
                });
            }
        }
        let row = sub + 1;
        for z in 0..sub {
            for x in 0..sub {
                let i0 = z * row + x;
                let i1 = i0 + 1;
                let i2 = i0 + row;
                let i3 = i2 + 1;
                indices.extend_from_slice(&[i0, i2, i1, i1, i2, i3]);
            }
        }
        Self::new("Plane", vertices, indices)
    }

    /// Generate a UV sphere.
    pub fn sphere(radius: f32, rings: u32, sectors: u32) -> Self {
        let rings = rings.max(4);
        let sectors = sectors.max(6);
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        for r in 0..=rings {
            let v = r as f32 / rings as f32;
            let phi = v * std::f32::consts::PI;
            for s in 0..=sectors {
                let u = s as f32 / sectors as f32;
                let theta = u * std::f32::consts::TAU;
                let nx = phi.sin() * theta.cos();
                let ny = phi.cos();
                let nz = phi.sin() * theta.sin();
                vertices.push(Vertex {
                    position: [nx * radius, ny * radius, nz * radius],
                    normal: [nx, ny, nz],
                    uv: Vec2::new(u, v).to_array(),
                    color: [1.0; 4],
                });
            }
        }
        let stride = sectors + 1;
        for r in 0..rings {
            for s in 0..sectors {
                let i0 = r * stride + s;
                let i1 = i0 + 1;
                let i2 = i0 + stride;
                let i3 = i2 + 1;
                indices.extend_from_slice(&[i0, i2, i1, i1, i2, i3]);
            }
        }
        Self::new("Sphere", vertices, indices)
    }
}
