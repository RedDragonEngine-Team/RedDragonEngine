//! High-Throughput Parallel SoA Particle Simulation, Procedural Noise (Value/fBm/Curl),
//! Blackbody Thermal Model, Curves/Gradients LUT64, Force Fields & Multi-Strategy Collisions
//! (`engine_render::niagara::soa_sim`).
//!
//! Designed for zero per-particle heap allocations, NaN/Inf runtime resilience (§24),
//! L1/SIMD cache locality, and automatic multi-core `rayon` parallel scaling from
//! 1,000 up to 1,000,000 active particles (§3, §7, §10, §11, §19, §25).

use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

/// Parallel chunk threshold: tuned empirically (Mandato 15 §33) so 10k-particle workloads stay
/// single-threaded (avoiding rayon wake-up overhead on unbalanced 2-chunk splits), while 32k..1M
/// particles saturate all CPU cores with L2-friendly 16k slices.
const PARALLEL_THRESHOLD: usize = 32_768;
const PARALLEL_CHUNK_SIZE: usize = 16_384;

/// Compact 32-byte GPU-ready particle for Vulkan Compute & Instanced Storage Buffers.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, Pod, Zeroable)]
pub struct CompactGpuParticle {
    /// `xyz` = world position, `w` = normalized age (`0..1`)
    pub pos_age: [f32; 4],
    /// `xyz` = velocity, `w` = world size
    pub vel_size: [f32; 4],
}

/// Extended 48-byte GPU instance record carrying packed RGBA8 color, emissive HDR boost,
/// rotation angle, and flipbook/shader mode flags for single-draw GPU instancing.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, Pod, Zeroable)]
pub struct GpuRenderParticleInstance {
    pub pos_size: [f32; 4],       // xyz = world pos, w = world size
    pub vel_rot: [f32; 4],        // xyz = velocity, w = rotation_rad
    pub color_emissive: [f32; 4], // rgb = HDR linear/sRGB * emissive, a = opacity
}

/// Deterministic Xorshift32 PRNG for reproducible particle seeds & visual regression testing.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct FastRng(pub u32);

impl Default for FastRng {
    fn default() -> Self {
        Self::new(0x9E37_79B9)
    }
}

impl FastRng {
    #[inline]
    pub fn new(seed: u32) -> Self {
        Self(seed.max(1))
    }
    #[inline]
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }
    #[inline]
    pub fn next_f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 * (1.0 / 16_777_216.0)
    }
    #[inline]
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next_f32()
    }
    #[inline]
    pub fn unit_vec3(&mut self) -> Vec3 {
        let z = self.range(-1.0, 1.0);
        let a = self.range(0.0, std::f32::consts::TAU);
        let r = (1.0 - z * z).max(0.0).sqrt();
        Vec3::new(r * a.cos(), z, r * a.sin())
    }
}

// ============================================================================
// SHARED PROCEDURAL NOISE (VALUE, FBM, DIVERGENCE-FREE CURL NOISE)
// ============================================================================

#[inline]
fn hash3(ix: i32, iy: i32, iz: i32, seed: u32) -> f32 {
    let mut h = (ix as u32).wrapping_mul(374_761_393)
        ^ (iy as u32).wrapping_mul(668_265_263)
        ^ (iz as u32).wrapping_mul(2_147_483_647)
        ^ seed.wrapping_mul(1_597_334_677);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) & 0x00FF_FFFF) as f32 / 16_777_215.0 * 2.0 - 1.0
}

#[inline]
fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

#[inline]
pub fn value_noise_3d(p: Vec3, seed: u32) -> f32 {
    if !p.is_finite() {
        return 0.0;
    }
    let f = p.floor();
    let (ix, iy, iz) = (f.x as i32, f.y as i32, f.z as i32);
    let d = p - f;
    let (ux, uy, uz) = (smooth(d.x), smooth(d.y), smooth(d.z));
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let c00 = lerp(hash3(ix, iy, iz, seed), hash3(ix + 1, iy, iz, seed), ux);
    let c10 = lerp(
        hash3(ix, iy + 1, iz, seed),
        hash3(ix + 1, iy + 1, iz, seed),
        ux,
    );
    let c01 = lerp(
        hash3(ix, iy, iz + 1, seed),
        hash3(ix + 1, iy, iz + 1, seed),
        ux,
    );
    let c11 = lerp(
        hash3(ix, iy + 1, iz + 1, seed),
        hash3(ix + 1, iy + 1, iz + 1, seed),
        ux,
    );
    lerp(lerp(c00, c10, uy), lerp(c01, c11, uy), uz)
}

pub fn fbm_3d(p: Vec3, seed: u32, octaves: u32, lacunarity: f32, persistence: f32) -> f32 {
    let mut sum = 0.0f32;
    let mut amp = 0.5f32;
    let mut freq = 1.0f32;
    for i in 0..octaves.clamp(1, 8) {
        sum += amp * value_noise_3d(p * freq, seed.wrapping_add(i * 101));
        freq *= lacunarity;
        amp *= persistence;
    }
    sum
}

/// Divergence-free 3D Curl Noise velocity field (ideal for realistic fire, smoke, magic & vortices).
#[inline]
pub fn curl_noise_3d(p: Vec3, seed: u32) -> Vec3 {
    let e = 0.05_f32;
    let inv2e = 0.5 / e;
    let n1 = |q: Vec3| value_noise_3d(q, seed);
    let n2 = |q: Vec3| value_noise_3d(q + Vec3::new(31.7, 17.3, 47.1), seed ^ 0x5A5A);
    let n3 = |q: Vec3| value_noise_3d(q + Vec3::new(11.3, 53.9, 19.7), seed ^ 0xA5A5);

    let dx = Vec3::new(e, 0.0, 0.0);
    let dy = Vec3::new(0.0, e, 0.0);
    let dz = Vec3::new(0.0, 0.0, e);

    let vx = (n3(p + dy) - n3(p - dy) - (n2(p + dz) - n2(p - dz))) * inv2e;
    let vy = (n1(p + dz) - n1(p - dz) - (n3(p + dx) - n3(p - dx))) * inv2e;
    let vz = (n2(p + dx) - n2(p - dx) - (n1(p + dy) - n1(p - dy))) * inv2e;
    Vec3::new(vx, vy, vz)
}

/// Physically inspired Blackbody Thermal Radiation RGB mapping (`temp_kelvin` in `500 K .. 10_000 K`).
/// Enables realistic combustion transitions: white-yellow core (`3200 K`) -> orange flame (`1800 K`)
/// -> deep crimson ember (`1000 K`) -> dark soot smoke (`< 650 K`) (§7).
#[inline]
pub fn blackbody_temperature_rgb(temp_kelvin: f32) -> [f32; 3] {
    let t = (temp_kelvin.clamp(500.0, 12_000.0)) / 100.0;
    if t < 6.5 {
        let soot = ((t - 5.0) / 1.5).clamp(0.0, 1.0);
        return [0.08 + 0.35 * soot, 0.06 + 0.05 * soot, 0.06];
    }
    let r = if t <= 66.0 {
        1.0
    } else {
        (1.292_936_2 * (t - 60.0).powf(-0.133_204_76)).clamp(0.0, 1.0)
    };
    let g = if t <= 66.0 {
        (0.390_081_58 * t.ln() - 0.631_841_4).clamp(0.0, 1.0)
    } else {
        (1.129_890_9 * (t - 60.0).powf(-0.075_514_85)).clamp(0.0, 1.0)
    };
    let b = if t >= 66.0 {
        1.0
    } else if t <= 19.0 {
        0.0
    } else {
        (0.543_206_8 * (t - 10.0).ln() - 1.196_254_1).clamp(0.0, 1.0)
    };
    [r, g, b]
}

// ============================================================================
// CURVES, COLOR GRADIENTS & 64-ENTRY GPU/CPU LOOKUP TABLES
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FloatCurve {
    pub keys: Vec<(f32, f32)>, // sorted (t in 0..1, value)
}

impl Default for FloatCurve {
    fn default() -> Self {
        Self {
            keys: vec![(0.0, 1.0), (1.0, 0.0)],
        }
    }
}

impl FloatCurve {
    pub fn constant(v: f32) -> Self {
        Self {
            keys: vec![(0.0, v), (1.0, v)],
        }
    }

    pub fn linear(start: f32, end: f32) -> Self {
        Self {
            keys: vec![(0.0, start), (1.0, end)],
        }
    }

    pub fn bell(peak: f32) -> Self {
        Self {
            keys: vec![(0.0, 0.0), (0.25, peak), (1.0, 0.0)],
        }
    }

    pub fn sample(&self, t: f32) -> f32 {
        if self.keys.is_empty() {
            return 0.0;
        }
        let t = if t.is_finite() {
            t.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if t <= self.keys[0].0 {
            return self.keys[0].1;
        }
        for w in self.keys.windows(2) {
            if t <= w[1].0 {
                let span = (w[1].0 - w[0].0).max(1e-5);
                let u = (t - w[0].0) / span;
                return w[0].1 + (w[1].1 - w[0].1) * u;
            }
        }
        self.keys.last().unwrap().1
    }

    /// Bakes curve into a cache-friendly 64-entry LUT for O(1) GPU/CPU evaluation.
    pub fn bake_lut64(&self) -> [f32; 64] {
        let mut lut = [0.0f32; 64];
        for (i, slot) in lut.iter_mut().enumerate() {
            *slot = self.sample(i as f32 / 63.0);
        }
        lut
    }
}

#[inline]
pub fn sample_lut64(lut: &[f32; 64], t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0) * 63.0;
    let i0 = (x as usize).min(62);
    let frac = x - i0 as f32;
    lut[i0] + (lut[i0 + 1] - lut[i0]) * frac
}

/// Multi-stop RGBA + Emissive Color Gradient over normalized particle lifetime (`0..1`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColorGradient {
    pub stops: Vec<(f32, [f32; 4])>,
}

impl Default for ColorGradient {
    fn default() -> Self {
        Self {
            stops: vec![
                (0.0, [1.0, 0.92, 0.65, 1.0]),
                (0.45, [1.0, 0.45, 0.10, 0.85]),
                (1.0, [0.18, 0.06, 0.04, 0.0]),
            ],
        }
    }
}

impl ColorGradient {
    pub fn two_stop(start: [f32; 4], end: [f32; 4]) -> Self {
        Self {
            stops: vec![(0.0, start), (1.0, end)],
        }
    }

    pub fn sample(&self, t: f32) -> [f32; 4] {
        if self.stops.is_empty() {
            return [1.0; 4];
        }
        let t = if t.is_finite() {
            t.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if t <= self.stops[0].0 {
            return self.stops[0].1;
        }
        for w in self.stops.windows(2) {
            if t <= w[1].0 {
                let span = (w[1].0 - w[0].0).max(1e-5);
                let u = (t - w[0].0) / span;
                return [
                    w[0].1[0] + (w[1].1[0] - w[0].1[0]) * u,
                    w[0].1[1] + (w[1].1[1] - w[0].1[1]) * u,
                    w[0].1[2] + (w[1].1[2] - w[0].1[2]) * u,
                    w[0].1[3] + (w[1].1[3] - w[0].1[3]) * u,
                ];
            }
        }
        self.stops.last().unwrap().1
    }

    pub fn bake_lut64(&self) -> [[f32; 4]; 64] {
        let mut lut = [[1.0f32; 4]; 64];
        for (i, slot) in lut.iter_mut().enumerate() {
            *slot = self.sample(i as f32 / 63.0);
        }
        lut
    }
}

#[inline]
pub fn pack_rgba8(c: [f32; 4]) -> u32 {
    let r = (c[0].clamp(0.0, 1.0) * 255.0) as u32;
    let g = (c[1].clamp(0.0, 1.0) * 255.0) as u32;
    let b = (c[2].clamp(0.0, 1.0) * 255.0) as u32;
    let a = (c[3].clamp(0.0, 1.0) * 255.0) as u32;
    r | (g << 8) | (b << 16) | (a << 24)
}

#[inline]
pub fn unpack_rgba8(packed: u32) -> [f32; 4] {
    let inv = 1.0 / 255.0;
    [
        (packed & 0xFF) as f32 * inv,
        ((packed >> 8) & 0xFF) as f32 * inv,
        ((packed >> 16) & 0xFF) as f32 * inv,
        ((packed >> 24) & 0xFF) as f32 * inv,
    ]
}

// ============================================================================
// EMISSION SHAPES, FORCE FIELDS, VECTOR FIELDS & COLLISION STRATEGIES (§3, §10, §11)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum EmissionShape {
    Point,
    Sphere {
        radius: f32,
        surface_only: bool,
    },
    Box {
        half_extents: Vec3,
    },
    Cone {
        angle_rad: f32,
        radius: f32,
        length: f32,
    },
    Cylinder {
        radius: f32,
        height: f32,
    },
    Torus {
        major_radius: f32,
        minor_radius: f32,
    },
    Ring {
        radius: f32,
    },
}

impl Default for EmissionShape {
    fn default() -> Self {
        Self::Sphere {
            radius: 0.15,
            surface_only: false,
        }
    }
}

impl EmissionShape {
    /// Samples a local offset & initial direction on/inside the geometric shape.
    pub fn sample(&self, rng: &mut FastRng) -> (Vec3, Vec3) {
        match *self {
            Self::Point => (Vec3::ZERO, Vec3::Y),
            Self::Sphere {
                radius,
                surface_only,
            } => {
                let dir = rng.unit_vec3();
                let r = if surface_only {
                    radius
                } else {
                    radius * rng.next_f32().cbrt()
                };
                (dir * r, dir)
            }
            Self::Box { half_extents } => {
                let p = Vec3::new(
                    rng.range(-half_extents.x, half_extents.x),
                    rng.range(-half_extents.y, half_extents.y),
                    rng.range(-half_extents.z, half_extents.z),
                );
                (p, p.normalize_or_zero())
            }
            Self::Cone {
                angle_rad,
                radius,
                length,
            } => {
                let a = rng.range(0.0, std::f32::consts::TAU);
                let u = rng.next_f32().sqrt();
                let base_r = radius * u;
                let tan_a = angle_rad.clamp(0.0, 1.45).tan();
                let dir =
                    Vec3::new(a.cos() * tan_a * u, 1.0, a.sin() * tan_a * u).normalize_or_zero();
                let h = rng.range(0.0, length.max(0.0));
                (
                    Vec3::new(a.cos() * base_r, 0.0, a.sin() * base_r) + dir * h,
                    dir,
                )
            }
            Self::Cylinder { radius, height } => {
                let a = rng.range(0.0, std::f32::consts::TAU);
                let r = radius * rng.next_f32().sqrt();
                let y = rng.range(-height * 0.5, height * 0.5);
                (
                    Vec3::new(a.cos() * r, y, a.sin() * r),
                    Vec3::new(a.cos(), 0.0, a.sin()),
                )
            }
            Self::Torus {
                major_radius,
                minor_radius,
            } => {
                let u = rng.range(0.0, std::f32::consts::TAU);
                let v = rng.range(0.0, std::f32::consts::TAU);
                let mr = minor_radius * rng.next_f32().sqrt();
                let ring = Vec3::new(u.cos() * major_radius, 0.0, u.sin() * major_radius);
                let off = Vec3::new(u.cos() * v.cos() * mr, v.sin() * mr, u.sin() * v.cos() * mr);
                (ring + off, (ring + off).normalize_or_zero())
            }
            Self::Ring { radius } => {
                let a = rng.range(0.0, std::f32::consts::TAU);
                let dir = Vec3::new(a.cos(), 0.0, a.sin());
                (dir * radius, dir)
            }
        }
    }
}

/// Sampled 3D Vector Field grid (`.fga` / Houdini / EmberGen compatible §10, §17).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VectorField3D {
    pub dims: [usize; 3],
    pub bounds_min: Vec3,
    pub bounds_max: Vec3,
    pub vectors: Vec<[f32; 3]>,
}

impl VectorField3D {
    pub fn procedural_vortex(dim: usize, extent: f32, swirl: f32, updraft: f32) -> Self {
        let d = dim.clamp(2, 64);
        let mut vectors = Vec::with_capacity(d * d * d);
        let bmin = Vec3::splat(-extent);
        let bmax = Vec3::splat(extent);
        for iz in 0..d {
            for _iy in 0..d {
                for ix in 0..d {
                    let fx = (ix as f32 / (d - 1) as f32) * 2.0 - 1.0;
                    let fz = (iz as f32 / (d - 1) as f32) * 2.0 - 1.0;
                    let r = Vec3::new(fx, 0.0, fz);
                    let tang = Vec3::Y.cross(r).normalize_or_zero() * swirl;
                    let pull = -r * 0.65;
                    vectors.push([tang.x + pull.x, updraft, tang.z + pull.z]);
                }
            }
        }
        Self {
            dims: [d, d, d],
            bounds_min: bmin,
            bounds_max: bmax,
            vectors,
        }
    }

    #[inline]
    pub fn sample(&self, world_pos: Vec3) -> Vec3 {
        let span = (self.bounds_max - self.bounds_min).max(Vec3::splat(1e-4));
        let uvw = ((world_pos - self.bounds_min) / span).clamp(Vec3::ZERO, Vec3::ONE);
        let [dx, dy, dz] = self.dims;
        if dx == 0 || dy == 0 || dz == 0 || self.vectors.len() < dx * dy * dz {
            return Vec3::ZERO;
        }
        let ix = ((uvw.x * (dx - 1) as f32).round() as usize).min(dx - 1);
        let iy = ((uvw.y * (dy - 1) as f32).round() as usize).min(dy - 1);
        let iz = ((uvw.z * (dz - 1) as f32).round() as usize).min(dz - 1);
        Vec3::from_array(self.vectors[(iz * dy + iy) * dx + ix])
    }
}

/// Selectable / auto-chosen Environmental Collision Strategy (§11).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum VfxCollisionStrategy {
    None,
    /// Infinite horizontal ground plane (`y = plane_y`).
    Plane {
        plane_y: f32,
        restitution: f32,
        friction: f32,
    },
    /// Analytical Signed Distance Sphere obstacle (fast O(1) character/shield deflection!).
    SdfSphere {
        center: Vec3,
        radius: f32,
        restitution: f32,
    },
    /// Axis-aligned solid obstacle box (buildings, vehicles, walls).
    SolidAabb {
        min: Vec3,
        max: Vec3,
        restitution: f32,
    },
    /// 2D Heightfield terrain grid (`nx * nz` heights over XZ bounds) — O(1) terrain & water splash collision!
    Heightfield {
        origin_xz: [f32; 2],
        cell_size: f32,
        nx: usize,
        nz: usize,
        heights: Vec<f32>,
        restitution: f32,
        friction: f32,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum VfxForceField {
    Gravity(Vec3),
    Wind {
        velocity: Vec3,
        drag: f32,
    },
    Vortex {
        center: Vec3,
        axis: Vec3,
        strength: f32,
        pull: f32,
    },
    Orbit {
        center: Vec3,
        axis: Vec3,
        angular_speed: f32,
    },
    Radial {
        center: Vec3,
        strength: f32,
        radius: f32,
    },
    CurlTurbulence {
        frequency: f32,
        strength: f32,
        seed: u32,
    },
    /// Thermal Buoyancy + Cooling (`§7` Fire & Smoke: hot particles rise proportional to `T - ambient_k` and cool over time!).
    ThermalBuoyancy {
        ambient_kelvin: f32,
        buoyancy_coeff: f32,
        cooling_rate: f32,
    },
    /// Sampled 3D Vector Field influence (`§10`).
    VectorField {
        field: VectorField3D,
        intensity: f32,
    },
    /// Lightweight PBF/SPH-inspired viscous damping & cohesion toward local center (`§10` viscous liquids).
    FluidCohesion {
        attractor: Vec3,
        viscosity: f32,
        surface_tension: f32,
    },
    PlaneBounce {
        plane_y: f32,
        restitution: f32,
        friction: f32,
    },
}

/// Collision hit record exported when a particle bounces (`max_events` bounded per frame for safety §24).
#[derive(Debug, Clone, Copy)]
pub struct ParticleCollisionHit {
    pub position: Vec3,
    pub normal: Vec3,
    pub velocity: Vec3,
    pub speed: f32,
}

/// Structure-of-Arrays (SoA) particle storage designed for L1/SIMD cache locality,
/// parallel `rayon` chunk updates, and 100k–1,000,000 particle throughput (§3, §19, §25).
#[derive(Debug, Default, Clone)]
pub struct SoaParticleBuffer {
    pub pos_x: Vec<f32>,
    pub pos_y: Vec<f32>,
    pub pos_z: Vec<f32>,
    pub vel_x: Vec<f32>,
    pub vel_y: Vec<f32>,
    pub vel_z: Vec<f32>,
    pub age: Vec<f32>,
    pub lifetime: Vec<f32>,
    pub size: Vec<f32>,
    pub rotation: Vec<f32>,
    pub temperature_k: Vec<f32>,
    pub emissive: Vec<f32>,
    pub mass_inv: Vec<f32>,
    pub seed: Vec<u32>,
    pub color_rgba8: Vec<u32>,
    pub custom_f32: Vec<f32>,
}

impl SoaParticleBuffer {
    pub fn with_capacity(cap: usize) -> Self {
        Self {
            pos_x: Vec::with_capacity(cap),
            pos_y: Vec::with_capacity(cap),
            pos_z: Vec::with_capacity(cap),
            vel_x: Vec::with_capacity(cap),
            vel_y: Vec::with_capacity(cap),
            vel_z: Vec::with_capacity(cap),
            age: Vec::with_capacity(cap),
            lifetime: Vec::with_capacity(cap),
            size: Vec::with_capacity(cap),
            rotation: Vec::with_capacity(cap),
            temperature_k: Vec::with_capacity(cap),
            emissive: Vec::with_capacity(cap),
            mass_inv: Vec::with_capacity(cap),
            seed: Vec::with_capacity(cap),
            color_rgba8: Vec::with_capacity(cap),
            custom_f32: Vec::with_capacity(cap),
        }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.pos_x.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.pos_x.is_empty()
    }

    pub fn clear(&mut self) {
        self.pos_x.clear();
        self.pos_y.clear();
        self.pos_z.clear();
        self.vel_x.clear();
        self.vel_y.clear();
        self.vel_z.clear();
        self.age.clear();
        self.lifetime.clear();
        self.size.clear();
        self.rotation.clear();
        self.temperature_k.clear();
        self.emissive.clear();
        self.mass_inv.clear();
        self.seed.clear();
        self.color_rgba8.clear();
        self.custom_f32.clear();
    }

    pub fn reserve(&mut self, additional: usize) {
        self.pos_x.reserve(additional);
        self.pos_y.reserve(additional);
        self.pos_z.reserve(additional);
        self.vel_x.reserve(additional);
        self.vel_y.reserve(additional);
        self.vel_z.reserve(additional);
        self.age.reserve(additional);
        self.lifetime.reserve(additional);
        self.size.reserve(additional);
        self.rotation.reserve(additional);
        self.temperature_k.reserve(additional);
        self.emissive.reserve(additional);
        self.mass_inv.reserve(additional);
        self.seed.reserve(additional);
        self.color_rgba8.reserve(additional);
        self.custom_f32.reserve(additional);
    }

    pub fn estimated_ram_bytes(&self) -> usize {
        self.len() * (14 * std::mem::size_of::<f32>() + 2 * std::mem::size_of::<u32>())
    }

    #[inline]
    fn swap_remove_at(&mut self, i: usize) {
        self.pos_x.swap_remove(i);
        self.pos_y.swap_remove(i);
        self.pos_z.swap_remove(i);
        self.vel_x.swap_remove(i);
        self.vel_y.swap_remove(i);
        self.vel_z.swap_remove(i);
        self.age.swap_remove(i);
        self.lifetime.swap_remove(i);
        self.size.swap_remove(i);
        self.rotation.swap_remove(i);
        self.temperature_k.swap_remove(i);
        self.emissive.swap_remove(i);
        self.mass_inv.swap_remove(i);
        self.seed.swap_remove(i);
        self.color_rgba8.swap_remove(i);
        self.custom_f32.swap_remove(i);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn spawn_burst(
        &mut self,
        count: usize,
        origin: Vec3,
        spread: Vec3,
        base_vel: Vec3,
        lifetime: f32,
        size: f32,
        rng: &mut FastRng,
    ) {
        self.spawn_shaped(
            count,
            origin,
            &EmissionShape::Box {
                half_extents: spread.abs(),
            },
            base_vel,
            Vec3::splat(1.5),
            lifetime,
            size,
            2400.0,
            1.5,
            1.0,
            0xFFFF_AA33,
            rng,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn spawn_shaped(
        &mut self,
        count: usize,
        origin: Vec3,
        shape: &EmissionShape,
        base_vel: Vec3,
        vel_jitter: Vec3,
        lifetime: f32,
        size: f32,
        initial_temp_k: f32,
        emissive: f32,
        mass: f32,
        rgba8: u32,
        rng: &mut FastRng,
    ) {
        if count == 0 || !origin.is_finite() || !base_vel.is_finite() {
            return;
        }
        let safe_lt = lifetime.max(0.02);
        let safe_size = size.max(0.001);
        let inv_mass = (1.0 / mass.max(0.01)).clamp(0.01, 100.0);
        // Pre-reserve all 16 SoA columns up front — eliminates exponential Vec realloc stalls at 500k..1M!
        self.reserve(count);

        for _ in 0..count {
            let (off, shape_dir) = shape.sample(rng);
            let p = origin + off;
            let v = base_vel
                + shape_dir * (vel_jitter.length() * 0.22)
                + Vec3::new(
                    rng.range(-vel_jitter.x, vel_jitter.x),
                    rng.range(-vel_jitter.y, vel_jitter.y),
                    rng.range(-vel_jitter.z, vel_jitter.z),
                );
            let p_seed = rng.next_u32();
            self.pos_x.push(p.x);
            self.pos_y.push(p.y);
            self.pos_z.push(p.z);
            self.vel_x.push(v.x);
            self.vel_y.push(v.y);
            self.vel_z.push(v.z);
            self.age.push(0.0);
            self.lifetime
                .push((safe_lt * rng.range(0.78, 1.22)).max(0.02));
            self.size.push(safe_size * rng.range(0.85, 1.18));
            self.rotation.push(rng.range(0.0, std::f32::consts::TAU));
            self.temperature_k.push(initial_temp_k);
            self.emissive.push(emissive);
            self.mass_inv.push(inv_mass);
            self.seed.push(p_seed);
            self.color_rgba8.push(rgba8);
            self.custom_f32.push(0.0);
        }
    }

    /// High-throughput SoA simulation step (automatically parallelizes across all CPU cores via `rayon`
    /// when `len >= 8,192`) + O(1) swap-remove compaction & NaN/Inf runtime guard (§19, §24).
    pub fn step(&mut self, dt: f32, forces: &[VfxForceField]) {
        self.step_with_collisions(dt, forces, &[], 0, &mut Vec::new());
    }

    /// Full SoA simulation step with multi-strategy environmental collisions & bounded event export.
    pub fn step_with_collisions(
        &mut self,
        dt: f32,
        forces: &[VfxForceField],
        collisions: &[VfxCollisionStrategy],
        max_collision_events: usize,
        out_hits: &mut Vec<ParticleCollisionHit>,
    ) {
        if !dt.is_finite() || dt <= 0.0 || self.is_empty() {
            return;
        }
        let dt = dt.clamp(0.0, 0.1);
        let n = self.len();

        if n >= PARALLEL_THRESHOLD {
            self.step_forces_and_integrate_parallel(dt, forces);
        } else {
            self.step_forces_and_integrate_serial(dt, forces);
        }

        // Apply multi-strategy environmental collisions (PlaneBounce inside `forces` + `collisions` slice)
        for f in forces {
            if let VfxForceField::PlaneBounce {
                plane_y,
                restitution,
                friction,
            } = *f
            {
                self.resolve_plane_collision(
                    plane_y,
                    restitution,
                    friction,
                    max_collision_events,
                    out_hits,
                );
            }
        }
        for col in collisions {
            match *col {
                VfxCollisionStrategy::None => {}
                VfxCollisionStrategy::Plane {
                    plane_y,
                    restitution,
                    friction,
                } => {
                    self.resolve_plane_collision(
                        plane_y,
                        restitution,
                        friction,
                        max_collision_events,
                        out_hits,
                    );
                }
                VfxCollisionStrategy::SdfSphere {
                    center,
                    radius,
                    restitution,
                } => {
                    let r = radius.max(0.01);
                    let r2 = r * r;
                    for j in 0..self.len() {
                        let d = Vec3::new(
                            self.pos_x[j] - center.x,
                            self.pos_y[j] - center.y,
                            self.pos_z[j] - center.z,
                        );
                        let d2 = d.length_squared();
                        if d2 < r2 && d2 > 1e-8 {
                            let dist = d2.sqrt();
                            let nrm = d / dist;
                            let pushed = center + nrm * r;
                            self.pos_x[j] = pushed.x;
                            self.pos_y[j] = pushed.y;
                            self.pos_z[j] = pushed.z;
                            let vel = Vec3::new(self.vel_x[j], self.vel_y[j], self.vel_z[j]);
                            let vn = vel.dot(nrm);
                            if vn < 0.0 {
                                let bounced = vel - nrm * ((1.0 + restitution) * vn);
                                self.vel_x[j] = bounced.x;
                                self.vel_y[j] = bounced.y;
                                self.vel_z[j] = bounced.z;
                                if out_hits.len() < max_collision_events {
                                    out_hits.push(ParticleCollisionHit {
                                        position: pushed,
                                        normal: nrm,
                                        velocity: bounced,
                                        speed: -vn,
                                    });
                                }
                            }
                        }
                    }
                }
                VfxCollisionStrategy::SolidAabb {
                    min,
                    max,
                    restitution,
                } => {
                    for j in 0..self.len() {
                        let p = Vec3::new(self.pos_x[j], self.pos_y[j], self.pos_z[j]);
                        if p.x > min.x
                            && p.x < max.x
                            && p.y > min.y
                            && p.y < max.y
                            && p.z > min.z
                            && p.z < max.z
                        {
                            let c = (min + max) * 0.5;
                            let he = (max - min) * 0.5;
                            let rel = (p - c) / he.max(Vec3::splat(1e-4));
                            if rel.y.abs() >= rel.x.abs() && rel.y.abs() >= rel.z.abs() {
                                self.pos_y[j] = if rel.y >= 0.0 { max.y } else { min.y };
                                self.vel_y[j] = -self.vel_y[j] * restitution;
                            } else if rel.x.abs() >= rel.z.abs() {
                                self.pos_x[j] = if rel.x >= 0.0 { max.x } else { min.x };
                                self.vel_x[j] = -self.vel_x[j] * restitution;
                            } else {
                                self.pos_z[j] = if rel.z >= 0.0 { max.z } else { min.z };
                                self.vel_z[j] = -self.vel_z[j] * restitution;
                            }
                        }
                    }
                }
                VfxCollisionStrategy::Heightfield {
                    origin_xz,
                    cell_size,
                    nx,
                    nz,
                    ref heights,
                    restitution,
                    friction,
                } => {
                    if nx > 0 && nz > 0 && heights.len() >= nx * nz {
                        let inv_cs = 1.0 / cell_size.max(0.01);
                        let fric = (1.0 - friction).clamp(0.0, 1.0);
                        for j in 0..self.len() {
                            let gx = (((self.pos_x[j] - origin_xz[0]) * inv_cs).floor() as isize)
                                .clamp(0, nx as isize - 1)
                                as usize;
                            let gz = (((self.pos_z[j] - origin_xz[1]) * inv_cs).floor() as isize)
                                .clamp(0, nz as isize - 1)
                                as usize;
                            let hy = heights[gz * nx + gx];
                            if self.pos_y[j] < hy {
                                self.pos_y[j] = hy;
                                if self.vel_y[j] < 0.0 {
                                    let impact_spd = -self.vel_y[j];
                                    self.vel_y[j] = impact_spd * restitution;
                                    self.vel_x[j] *= fric;
                                    self.vel_z[j] *= fric;
                                    if impact_spd > 0.35 && out_hits.len() < max_collision_events {
                                        out_hits.push(ParticleCollisionHit {
                                            position: Vec3::new(self.pos_x[j], hy, self.pos_z[j]),
                                            normal: Vec3::Y,
                                            velocity: Vec3::new(
                                                self.vel_x[j],
                                                self.vel_y[j],
                                                self.vel_z[j],
                                            ),
                                            speed: impact_spd,
                                        });
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // O(1) in-place swap-remove compaction for expired or non-finite (NaN/Inf safety §24) particles
        let mut i = 0;
        while i < self.pos_x.len() {
            let dead = self.age[i] >= self.lifetime[i]
                || !self.pos_x[i].is_finite()
                || !self.pos_y[i].is_finite()
                || !self.pos_z[i].is_finite()
                || !self.vel_x[i].is_finite()
                || !self.vel_y[i].is_finite()
                || !self.vel_z[i].is_finite();
            if dead {
                self.swap_remove_at(i);
            } else {
                i += 1;
            }
        }
    }

    fn resolve_plane_collision(
        &mut self,
        plane_y: f32,
        restitution: f32,
        friction: f32,
        max_events: usize,
        out_hits: &mut Vec<ParticleCollisionHit>,
    ) {
        let fric = (1.0 - friction).clamp(0.0, 1.0);
        if self.len() >= PARALLEL_THRESHOLD && max_events == 0 {
            self.pos_y
                .par_chunks_mut(PARALLEL_CHUNK_SIZE)
                .zip(self.vel_x.par_chunks_mut(PARALLEL_CHUNK_SIZE))
                .zip(self.vel_y.par_chunks_mut(PARALLEL_CHUNK_SIZE))
                .zip(self.vel_z.par_chunks_mut(PARALLEL_CHUNK_SIZE))
                .for_each(|(((py, vx), vy), vz)| {
                    for j in 0..py.len() {
                        if py[j] < plane_y {
                            py[j] = plane_y;
                            if vy[j] < 0.0 {
                                vy[j] = -vy[j] * restitution;
                            }
                            vx[j] *= fric;
                            vz[j] *= fric;
                        }
                    }
                });
            return;
        }
        for j in 0..self.pos_y.len() {
            if self.pos_y[j] < plane_y {
                self.pos_y[j] = plane_y;
                if self.vel_y[j] < 0.0 {
                    let spd = -self.vel_y[j];
                    self.vel_y[j] = spd * restitution;
                    if spd > 0.3 && out_hits.len() < max_events {
                        out_hits.push(ParticleCollisionHit {
                            position: Vec3::new(self.pos_x[j], plane_y, self.pos_z[j]),
                            normal: Vec3::Y,
                            velocity: Vec3::new(
                                self.vel_x[j] * fric,
                                self.vel_y[j],
                                self.vel_z[j] * fric,
                            ),
                            speed: spd,
                        });
                    }
                }
                self.vel_x[j] *= fric;
                self.vel_z[j] *= fric;
            }
        }
    }

    fn step_forces_and_integrate_serial(&mut self, dt: f32, forces: &[VfxForceField]) {
        apply_forces_and_integrate_slice(
            dt,
            forces,
            &mut self.pos_x,
            &mut self.pos_y,
            &mut self.pos_z,
            &mut self.vel_x,
            &mut self.vel_y,
            &mut self.vel_z,
            &mut self.age,
            &mut self.temperature_k,
        );
    }

    fn step_forces_and_integrate_parallel(&mut self, dt: f32, forces: &[VfxForceField]) {
        self.pos_x
            .par_chunks_mut(PARALLEL_CHUNK_SIZE)
            .zip(self.pos_y.par_chunks_mut(PARALLEL_CHUNK_SIZE))
            .zip(self.pos_z.par_chunks_mut(PARALLEL_CHUNK_SIZE))
            .zip(self.vel_x.par_chunks_mut(PARALLEL_CHUNK_SIZE))
            .zip(self.vel_y.par_chunks_mut(PARALLEL_CHUNK_SIZE))
            .zip(self.vel_z.par_chunks_mut(PARALLEL_CHUNK_SIZE))
            .zip(self.age.par_chunks_mut(PARALLEL_CHUNK_SIZE))
            .zip(self.temperature_k.par_chunks_mut(PARALLEL_CHUNK_SIZE))
            .for_each(|(((((((px, py), pz), vx), vy), vz), age), temp)| {
                apply_forces_and_integrate_slice(dt, forces, px, py, pz, vx, vy, vz, age, temp);
            });
    }

    /// Packs live SoA particles into compact 32-byte GPU storage buffer structs (parallelized at 10k+!).
    pub fn pack_gpu_particles(&self, out: &mut Vec<CompactGpuParticle>) {
        let n = self.len();
        out.clear();
        if n == 0 {
            return;
        }
        if n >= PARALLEL_THRESHOLD {
            out.resize(n, CompactGpuParticle::default());
            out.par_chunks_mut(PARALLEL_CHUNK_SIZE)
                .enumerate()
                .for_each(|(ci, chunk)| {
                    let base = ci * PARALLEL_CHUNK_SIZE;
                    for (k, dst) in chunk.iter_mut().enumerate() {
                        let i = base + k;
                        let norm_age = (self.age[i] / self.lifetime[i].max(1e-4)).clamp(0.0, 1.0);
                        *dst = CompactGpuParticle {
                            pos_age: [self.pos_x[i], self.pos_y[i], self.pos_z[i], norm_age],
                            vel_size: [self.vel_x[i], self.vel_y[i], self.vel_z[i], self.size[i]],
                        };
                    }
                });
        } else {
            out.reserve(n);
            for i in 0..n {
                let norm_age = (self.age[i] / self.lifetime[i].max(1e-4)).clamp(0.0, 1.0);
                out.push(CompactGpuParticle {
                    pos_age: [self.pos_x[i], self.pos_y[i], self.pos_z[i], norm_age],
                    vel_size: [self.vel_x[i], self.vel_y[i], self.vel_z[i], self.size[i]],
                });
            }
        }
    }

    /// Packs live SoA particles into 48-byte `GpuRenderParticleInstance` records (position, size, velocity, rotation, HDR RGBA).
    pub fn pack_gpu_render_instances(&self, out: &mut Vec<GpuRenderParticleInstance>) {
        let n = self.len();
        out.clear();
        if n == 0 {
            return;
        }
        out.reserve(n);
        for i in 0..n {
            let packed = self.color_rgba8[i];
            let e = self.emissive[i];
            let r = ((packed & 0xFF) as f32 / 255.0) * e;
            let g = (((packed >> 8) & 0xFF) as f32 / 255.0) * e;
            let b = (((packed >> 16) & 0xFF) as f32 / 255.0) * e;
            let a = ((packed >> 24) & 0xFF) as f32 / 255.0;
            out.push(GpuRenderParticleInstance {
                pos_size: [self.pos_x[i], self.pos_y[i], self.pos_z[i], self.size[i]],
                vel_rot: [
                    self.vel_x[i],
                    self.vel_y[i],
                    self.vel_z[i],
                    self.rotation[i],
                ],
                color_emissive: [r, g, b, a],
            });
        }
    }
}

#[allow(clippy::too_many_arguments)]
#[inline]
fn apply_forces_and_integrate_slice(
    dt: f32,
    forces: &[VfxForceField],
    px: &mut [f32],
    py: &mut [f32],
    pz: &mut [f32],
    vx: &mut [f32],
    vy: &mut [f32],
    vz: &mut [f32],
    age: &mut [f32],
    temp: &mut [f32],
) {
    let n = px.len();
    for f in forces {
        match *f {
            VfxForceField::Gravity(g) => {
                let (gx, gy, gz) = (g.x * dt, g.y * dt, g.z * dt);
                for i in 0..n {
                    vx[i] += gx;
                    vy[i] += gy;
                    vz[i] += gz;
                }
            }
            VfxForceField::Wind { velocity, drag } => {
                let k = (drag * dt).clamp(0.0, 1.0);
                for i in 0..n {
                    vx[i] += (velocity.x - vx[i]) * k;
                    vy[i] += (velocity.y - vy[i]) * k;
                    vz[i] += (velocity.z - vz[i]) * k;
                }
            }
            VfxForceField::Vortex {
                center,
                axis,
                strength,
                pull,
            } => {
                let ax = axis.normalize_or_zero();
                for i in 0..n {
                    let r = Vec3::new(px[i] - center.x, py[i] - center.y, pz[i] - center.z);
                    let tangent = ax.cross(r).normalize_or_zero();
                    let inward = -r.normalize_or_zero();
                    let acc = (tangent * strength + inward * pull) * dt;
                    vx[i] += acc.x;
                    vy[i] += acc.y;
                    vz[i] += acc.z;
                }
            }
            VfxForceField::Orbit {
                center,
                axis,
                angular_speed,
            } => {
                let ax = axis.normalize_or_zero();
                for i in 0..n {
                    let r = Vec3::new(px[i] - center.x, py[i] - center.y, pz[i] - center.z);
                    let tang = ax.cross(r) * angular_speed;
                    vx[i] = vx[i] * 0.92 + tang.x * 0.08;
                    vy[i] = vy[i] * 0.92 + tang.y * 0.08;
                    vz[i] = vz[i] * 0.92 + tang.z * 0.08;
                }
            }
            VfxForceField::Radial {
                center,
                strength,
                radius,
            } => {
                let r2_max = radius.max(0.01) * radius.max(0.01);
                for i in 0..n {
                    let d = Vec3::new(px[i] - center.x, py[i] - center.y, pz[i] - center.z);
                    let d2 = d.length_squared();
                    if d2 < r2_max && d2 > 1e-6 {
                        let inv_d = d2.sqrt().recip();
                        let falloff = 1.0 - (d2 / r2_max);
                        let impulse = strength * falloff * dt * inv_d;
                        vx[i] += d.x * impulse;
                        vy[i] += d.y * impulse;
                        vz[i] += d.z * impulse;
                    }
                }
            }
            VfxForceField::CurlTurbulence {
                frequency,
                strength,
                seed,
            } => {
                let s_dt = strength * dt;
                for i in 0..n {
                    let c = curl_noise_3d(Vec3::new(px[i], py[i], pz[i]) * frequency, seed);
                    vx[i] += c.x * s_dt;
                    vy[i] += c.y * s_dt;
                    vz[i] += c.z * s_dt;
                }
            }
            VfxForceField::ThermalBuoyancy {
                ambient_kelvin,
                buoyancy_coeff,
                cooling_rate,
            } => {
                let cool = (cooling_rate * dt).clamp(0.0, 0.95);
                for i in 0..n {
                    let excess = (temp[i] - ambient_kelvin).max(0.0);
                    vy[i] += excess * buoyancy_coeff * 0.001 * dt;
                    temp[i] -= excess * cool;
                }
            }
            VfxForceField::VectorField {
                ref field,
                intensity,
            } => {
                let k = intensity * dt;
                for i in 0..n {
                    let v = field.sample(Vec3::new(px[i], py[i], pz[i]));
                    vx[i] += v.x * k;
                    vy[i] += v.y * k;
                    vz[i] += v.z * k;
                }
            }
            VfxForceField::FluidCohesion {
                attractor,
                viscosity,
                surface_tension,
            } => {
                let damp = (1.0 - viscosity * dt).clamp(0.2, 1.0);
                let pull = surface_tension * dt;
                for i in 0..n {
                    let to_c = attractor - Vec3::new(px[i], py[i], pz[i]);
                    vx[i] = (vx[i] + to_c.x * pull) * damp;
                    vy[i] = (vy[i] + to_c.y * pull) * damp;
                    vz[i] = (vz[i] + to_c.z * pull) * damp;
                }
            }
            VfxForceField::PlaneBounce { .. } => {}
        }
    }

    // Fused linear integration pass (auto-vectorized by LLVM in Release builds!)
    for i in 0..n {
        age[i] += dt;
        px[i] += vx[i] * dt;
        py[i] += vy[i] * dt;
        pz[i] += vz[i] * dt;
    }
}
