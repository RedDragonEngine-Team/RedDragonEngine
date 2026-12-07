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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeshData {
    pub name: String,
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub skin_weights: Vec<SkinWeight>,
    pub material_name: String,
    pub lod_meshes: Vec<(f32, Vec<u32>)>, // (distance_threshold, simplified_indices)
    #[serde(default = "Aabb::empty")]
    cached_aabb: Aabb,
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
            cached_aabb,
        }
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
            ([0.0, 0.0, 1.0], [[-h, -h, h], [h, -h, h], [h, h, h], [-h, h, h]]),
            ([0.0, 0.0, -1.0], [[h, -h, -h], [-h, -h, -h], [-h, h, -h], [h, h, -h]]),
            ([1.0, 0.0, 0.0], [[h, -h, h], [h, -h, -h], [h, h, -h], [h, h, h]]),
            ([-1.0, 0.0, 0.0], [[-h, -h, -h], [-h, -h, h], [-h, h, h], [-h, h, -h]]),
            ([0.0, 1.0, 0.0], [[-h, h, h], [h, h, h], [h, h, -h], [-h, h, -h]]),
            ([0.0, -1.0, 0.0], [[-h, -h, -h], [h, -h, -h], [h, -h, h], [-h, -h, h]]),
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

    /// Local-space barrel muzzle tip offset of [`MeshData::pistol`], pointing along `+Z`.
    pub const PISTOL_MUZZLE_LOCAL: Vec3 = Vec3::new(0.0, 0.048, 0.168);

    /// Generate a detailed procedural 3D tactical handgun (`Remy_Pistol`), centered at the grip/palm
    /// anchor `(0, 0, 0)` with the barrel pointing along `+Z` and the top slide along `+Y`.
    pub fn pistol() -> Self {
        let mut vertices = Vec::with_capacity(256);
        let mut indices = Vec::with_capacity(384);

        let mut push_box = |center: Vec3, half: Vec3, pitch_rad: f32, color: [f32; 4]| {
            let rot = glam::Quat::from_rotation_x(pitch_rad);
            let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
                ([0.0, 0.0, 1.0], [[-half.x, -half.y, half.z], [half.x, -half.y, half.z], [half.x, half.y, half.z], [-half.x, half.y, half.z]]),
                ([0.0, 0.0, -1.0], [[half.x, -half.y, -half.z], [-half.x, -half.y, -half.z], [-half.x, half.y, -half.z], [half.x, half.y, -half.z]]),
                ([1.0, 0.0, 0.0], [[half.x, -half.y, half.z], [half.x, -half.y, -half.z], [half.x, half.y, -half.z], [half.x, half.y, half.z]]),
                ([-1.0, 0.0, 0.0], [[-half.x, -half.y, -half.z], [-half.x, -half.y, half.z], [-half.x, half.y, half.z], [-half.x, half.y, -half.z]]),
                ([0.0, 1.0, 0.0], [[-half.x, half.y, half.z], [half.x, half.y, half.z], [half.x, half.y, -half.z], [-half.x, half.y, -half.z]]),
                ([0.0, -1.0, 0.0], [[-half.x, -half.y, -half.z], [half.x, -half.y, -half.z], [half.x, -half.y, half.z], [-half.x, -half.y, half.z]]),
            ];
            let uvs = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
            for (n, corners) in faces {
                let base = vertices.len() as u32;
                let rn = (rot * Vec3::from_array(n)).normalize_or_zero().to_array();
                for (c, uv) in corners.iter().zip(uvs.iter()) {
                    let p = center + rot * Vec3::from_array(*c);
                    vertices.push(Vertex {
                        position: p.to_array(),
                        normal: rn,
                        uv: *uv,
                        color,
                    });
                }
                indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
            }
        };

        let polymer = [0.16, 0.17, 0.19, 1.0];
        let gunmetal = [0.28, 0.30, 0.34, 1.0];
        let steel = [0.46, 0.49, 0.54, 1.0];
        let sight = [0.78, 0.92, 0.80, 1.0];

        // 1. Ergonomic angled pistol grip + magazine baseplate
        push_box(Vec3::new(0.0, -0.042, -0.014), Vec3::new(0.015, 0.052, 0.022), 0.24, polymer);
        push_box(Vec3::new(0.0, -0.094, -0.026), Vec3::new(0.016, 0.008, 0.025), 0.24, gunmetal);
        // 2. Lower receiver / tactical rail frame
        push_box(Vec3::new(0.0, 0.020, 0.052), Vec3::new(0.015, 0.014, 0.088), 0.0, polymer);
        // 3. Upper slide
        push_box(Vec3::new(0.0, 0.048, 0.054), Vec3::new(0.016, 0.018, 0.098), 0.0, gunmetal);
        // 4. Protruding steel barrel + muzzle crown (tip at z = +0.168, y = +0.048)
        push_box(Vec3::new(0.0, 0.048, 0.156), Vec3::new(0.0085, 0.0085, 0.012), 0.0, steel);
        // 5. Trigger guard (bottom bar + front strut) & trigger
        push_box(Vec3::new(0.0, -0.012, 0.040), Vec3::new(0.007, 0.004, 0.028), 0.0, polymer);
        push_box(Vec3::new(0.0, 0.004, 0.066), Vec3::new(0.007, 0.015, 0.004), -0.18, polymer);
        push_box(Vec3::new(0.0, 0.002, 0.036), Vec3::new(0.003, 0.011, 0.003), 0.28, steel);
        // 6. Iron sights (front post + rear notch)
        push_box(Vec3::new(0.0, 0.070, 0.140), Vec3::new(0.003, 0.006, 0.005), 0.0, sight);
        push_box(Vec3::new(-0.009, 0.070, -0.036), Vec3::new(0.0035, 0.0055, 0.005), 0.0, sight);
        push_box(Vec3::new(0.009, 0.070, -0.036), Vec3::new(0.0035, 0.0055, 0.005), 0.0, sight);

        let mut mesh = Self::new("TacticalPistol", vertices, indices);
        mesh.material_name = "pistol_metal".into();
        mesh
    }
}
