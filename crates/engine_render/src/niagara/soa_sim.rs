//! High-Throughput SoA Particle Simulation, Procedural Noise (Value/fBm/Curl), Curves/LUTs & Force Fields (`engine_render::niagara::soa_sim`).

use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use serde::{Deserialize, Serialize};

/// Compact 32-byte GPU-ready particle (vs 64+ byte AoS) for Vulkan Compute Storage Buffers.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, Pod, Zeroable)]
pub struct CompactGpuParticle {
    pub pos_age: [f32; 4],    // xyz = position, w = normalized age (0..1)
    pub vel_size: [f32; 4],   // xyz = velocity, w = size
}

/// Deterministic Xorshift32 PRNG for reproducible particle seeds & visual regression testing.
#[derive(Debug, Clone, Copy)]
pub struct FastRng(pub u32);

impl FastRng {
    pub fn new(seed: u32) -> Self { Self(seed.max(1)) }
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
fn smooth(t: f32) -> f32 { t * t * (3.0 - 2.0 * t) }

pub fn value_noise_3d(p: Vec3, seed: u32) -> f32 {
    let f = p.floor();
    let (ix, iy, iz) = (f.x as i32, f.y as i32, f.z as i32);
    let d = p - f;
    let (ux, uy, uz) = (smooth(d.x), smooth(d.y), smooth(d.z));
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let c00 = lerp(hash3(ix, iy, iz, seed), hash3(ix + 1, iy, iz, seed), ux);
    let c10 = lerp(hash3(ix, iy + 1, iz, seed), hash3(ix + 1, iy + 1, iz, seed), ux);
    let c01 = lerp(hash3(ix, iy, iz + 1, seed), hash3(ix + 1, iy, iz + 1, seed), ux);
    let c11 = lerp(hash3(ix, iy + 1, iz + 1, seed), hash3(ix + 1, iy + 1, iz + 1, seed), ux);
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

/// Divergence-free 3D Curl Noise velocity field (ideal for fire, smoke, magic & vortices).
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

// ============================================================================
// CURVES, GRADIENTS & 64-ENTRY GPU/CPU LOOKUP TABLES
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FloatCurve {
    pub keys: Vec<(f32, f32)>, // sorted (t in 0..1, value)
}

impl FloatCurve {
    pub fn sample(&self, t: f32) -> f32 {
        if self.keys.is_empty() { return 0.0; }
        let t = t.clamp(0.0, 1.0);
        if t <= self.keys[0].0 { return self.keys[0].1; }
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

// ============================================================================
// FORCE FIELDS & HIGH-THROUGHPUT SoA PARTICLE BUFFER
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum VfxForceField {
    Gravity(Vec3),
    Wind { velocity: Vec3, drag: f32 },
    Vortex { center: Vec3, axis: Vec3, strength: f32, pull: f32 },
    Radial { center: Vec3, strength: f32, radius: f32 },
    CurlTurbulence { frequency: f32, strength: f32, seed: u32 },
    PlaneBounce { plane_y: f32, restitution: f32, friction: f32 },
}

/// Structure-of-Arrays (SoA) particle storage designed for L1 cache locality & 100k–500k particle throughput.
#[derive(Debug, Default)]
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
    pub color_rgba8: Vec<u32>,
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
            color_rgba8: Vec::with_capacity(cap),
        }
    }

    #[inline]
    pub fn len(&self) -> usize { self.pos_x.len() }
    #[inline]
    pub fn is_empty(&self) -> bool { self.pos_x.is_empty() }

    pub fn estimated_ram_bytes(&self) -> usize {
        self.len() * (9 * std::mem::size_of::<f32>() + std::mem::size_of::<u32>())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn spawn_burst(&mut self, count: usize, origin: Vec3, spread: Vec3, base_vel: Vec3, lifetime: f32, size: f32, rng: &mut FastRng) {
        for _ in 0..count {
            self.pos_x.push(origin.x + rng.range(-spread.x, spread.x));
            self.pos_y.push(origin.y + rng.range(-spread.y, spread.y));
            self.pos_z.push(origin.z + rng.range(-spread.z, spread.z));
            self.vel_x.push(base_vel.x + rng.range(-1.5, 1.5));
            self.vel_y.push(base_vel.y + rng.range(-1.5, 1.5));
            self.vel_z.push(base_vel.z + rng.range(-1.5, 1.5));
            self.age.push(0.0);
            self.lifetime.push((lifetime * rng.range(0.75, 1.25)).max(0.05));
            self.size.push(size);
            self.color_rgba8.push(0xFFFF_AA33);
        }
    }

    /// Cache-friendly SoA simulation step + O(1) swap-remove compaction for dead particles.
    pub fn step(&mut self, dt: f32, forces: &[VfxForceField]) {
        let dt = dt.clamp(0.0, 0.1);
        let n = self.len();

        // 1. Apply composable force fields across tight linear arrays
        for f in forces {
            match *f {
                VfxForceField::Gravity(g) => {
                    let (gx, gy, gz) = (g.x * dt, g.y * dt, g.z * dt);
                    for i in 0..n {
                        self.vel_x[i] += gx;
                        self.vel_y[i] += gy;
                        self.vel_z[i] += gz;
                    }
                }
                VfxForceField::Wind { velocity, drag } => {
                    let k = (drag * dt).clamp(0.0, 1.0);
                    for i in 0..n {
                        self.vel_x[i] += (velocity.x - self.vel_x[i]) * k;
                        self.vel_y[i] += (velocity.y - self.vel_y[i]) * k;
                        self.vel_z[i] += (velocity.z - self.vel_z[i]) * k;
                    }
                }
                VfxForceField::Vortex { center, axis, strength, pull } => {
                    let ax = axis.normalize_or_zero();
                    for i in 0..n {
                        let r = Vec3::new(self.pos_x[i] - center.x, self.pos_y[i] - center.y, self.pos_z[i] - center.z);
                        let tangent = ax.cross(r).normalize_or_zero();
                        let inward = -r.normalize_or_zero();
                        let acc = (tangent * strength + inward * pull) * dt;
                        self.vel_x[i] += acc.x;
                        self.vel_y[i] += acc.y;
                        self.vel_z[i] += acc.z;
                    }
                }
                VfxForceField::Radial { center, strength, radius } => {
                    let r2_max = radius.max(0.01) * radius.max(0.01);
                    for i in 0..n {
                        let d = Vec3::new(self.pos_x[i] - center.x, self.pos_y[i] - center.y, self.pos_z[i] - center.z);
                        let d2 = d.length_squared();
                        if d2 < r2_max && d2 > 1e-6 {
                            let inv_d = d2.sqrt().recip();
                            let falloff = 1.0 - (d2 / r2_max);
                            let impulse = strength * falloff * dt * inv_d;
                            self.vel_x[i] += d.x * impulse;
                            self.vel_y[i] += d.y * impulse;
                            self.vel_z[i] += d.z * impulse;
                        }
                    }
                }
                VfxForceField::CurlTurbulence { frequency, strength, seed } => {
                    for i in 0..n {
                        let c = curl_noise_3d(Vec3::new(self.pos_x[i], self.pos_y[i], self.pos_z[i]) * frequency, seed);
                        self.vel_x[i] += c.x * strength * dt;
                        self.vel_y[i] += c.y * strength * dt;
                        self.vel_z[i] += c.z * strength * dt;
                    }
                }
                VfxForceField::PlaneBounce { .. } => {}
            }
        }

        // 2. Integrate positions + ages & swap-remove expired particles in-place (zero allocation!)
        let mut i = 0;
        while i < self.pos_x.len() {
            self.age[i] += dt;
            if self.age[i] >= self.lifetime[i] {
                self.pos_x.swap_remove(i);
                self.pos_y.swap_remove(i);
                self.pos_z.swap_remove(i);
                self.vel_x.swap_remove(i);
                self.vel_y.swap_remove(i);
                self.vel_z.swap_remove(i);
                self.age.swap_remove(i);
                self.lifetime.swap_remove(i);
                self.size.swap_remove(i);
                self.color_rgba8.swap_remove(i);
            } else {
                self.pos_x[i] += self.vel_x[i] * dt;
                self.pos_y[i] += self.vel_y[i] * dt;
                self.pos_z[i] += self.vel_z[i] * dt;
                i += 1;
            }
        }

        // 3. Post-integration plane collisions (guarantees particles never dip below plane_y!)
        for f in forces {
            if let VfxForceField::PlaneBounce { plane_y, restitution, friction } = *f {
                let fric = (1.0 - friction).clamp(0.0, 1.0);
                for j in 0..self.pos_y.len() {
                    if self.pos_y[j] < plane_y {
                        self.pos_y[j] = plane_y;
                        if self.vel_y[j] < 0.0 {
                            self.vel_y[j] = -self.vel_y[j] * restitution;
                        }
                        self.vel_x[j] *= fric;
                        self.vel_z[j] *= fric;
                    }
                }
            }
        }
    }

    /// Packs live SoA particles into compact 32-byte GPU storage buffer structs.
    pub fn pack_gpu_particles(&self, out: &mut Vec<CompactGpuParticle>) {
        out.clear();
        out.reserve(self.len());
        for i in 0..self.len() {
            let norm_age = (self.age[i] / self.lifetime[i].max(1e-4)).clamp(0.0, 1.0);
            out.push(CompactGpuParticle {
                pos_age: [self.pos_x[i], self.pos_y[i], self.pos_z[i], norm_age],
                vel_size: [self.vel_x[i], self.vel_y[i], self.vel_z[i], self.size[i]],
            });
        }
    }
}
