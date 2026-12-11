//! DragonFX Ultra — Stateless/Lightweight VFX, Compiler Attribute Trimming (32B vs 64B),
//! Unified Multi-Emitter GPU Arena, Quality Policies & Dynamic Budget Controller
//! (`engine_render::niagara::dragonfx_ultra`, Mandato 17 §4–§7, §35, §42, §81).

use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// ============================================================================
// 1. FIXED QUALITY VS ADAPTIVE QUALITY BENCHMARK & RUNTIME MODES (§4)
// ============================================================================

/// Distinguishes apples-to-apples Fixed Quality measurement from Adaptive Quality scaling (§4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum VfxQualityMode {
    /// Strict identical particle size, density, and coverage across all particle counts (no silent shrinking!).
    #[default]
    FixedQuality,
    /// Enables overdraw-aware adaptive particle size attenuation and automatic LOD scaling.
    AdaptiveQuality,
}

// ============================================================================
// 2. STATELESS / LIGHTWEIGHT VFX MODE & EXECUTION ADVISOR (§5)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum VfxExecutionMode {
    Stateless,
    Lightweight,
    CpuSimulated,
    GpuSimulated,
    Hybrid,
    #[default]
    Automatic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StatelessMotionKind {
    ShockwaveRing,
    RadialSparkBurst,
    FlashPulse,
    MagicCircleSpin,
    RisingEmbers,
    ProjectileStreak,
    /// Mandato 17 Parte II (§88): Analytical spiral vortex, harmonic wave, cubic Bezier & attraction/repulsion!
    SpiralVortex,
    HarmonicWave,
    CubicBezierPath,
    AttractorCollapse,
}

/// Zero-persistent-buffer analytical VFX evaluator inspired by UE5.9 Niagara Stateless (§5).
/// Computes every particle's position, size, and HDR color directly from `(time_s, seed, index)`
/// without allocating persistent state SSBOs or running stateful integration!
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatelessVfxSystem {
    pub name: String,
    pub motion: StatelessMotionKind,
    pub particle_count: u32,
    pub duration_s: f32,
    pub looping: bool,
    pub origin: [f32; 3],
    pub base_radius: f32,
    pub expansion_speed: f32,
    pub gravity_y: f32,
    pub base_size: f32,
    pub color_start_hdr: [f32; 4],
    pub color_end_hdr: [f32; 4],
    pub seed: u32,
}

impl Default for StatelessVfxSystem {
    fn default() -> Self {
        Self {
            name: "StatelessShockwave".into(),
            motion: StatelessMotionKind::ShockwaveRing,
            particle_count: 128,
            duration_s: 0.85,
            looping: false,
            origin: [0.0, 0.2, 0.0],
            base_radius: 0.4,
            expansion_speed: 8.5,
            gravity_y: -9.81,
            base_size: 0.14,
            color_start_hdr: [1.0, 0.92, 0.72, 1.0],
            color_end_hdr: [0.25, 0.72, 1.0, 0.0],
            seed: 42,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct EvaluatedStatelessParticle {
    pub pos: Vec3,
    pub size: f32,
    pub color_hdr: [f32; 4],
    pub alive: bool,
}

#[inline]
fn stateless_hash(mut x: u32) -> f32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    (x & 0x00FF_FFFF) as f32 / 16_777_215.0
}

impl StatelessVfxSystem {
    /// Analytical closed-form evaluation at arbitrary `time_s` (allows instant scrubbing & zero state RAM!).
    #[inline]
    pub fn evaluate_particle(&self, index: u32, time_s: f32) -> EvaluatedStatelessParticle {
        let dur = self.duration_s.max(0.01);
        let t_local = if self.looping {
            time_s.rem_euclid(dur)
        } else {
            time_s
        };
        if !self.looping && (t_local < 0.0 || t_local >= dur) {
            return EvaluatedStatelessParticle::default();
        }
        let u = (t_local / dur).clamp(0.0, 1.0);
        let s0 = stateless_hash(index.wrapping_mul(747_796_405).wrapping_add(self.seed));
        let s1 = stateless_hash(
            index
                .wrapping_mul(2_891_336_453)
                .wrapping_add(self.seed ^ 0x9e37),
        );
        let s2 = stateless_hash(
            index
                .wrapping_mul(1_664_525)
                .wrapping_add(self.seed ^ 0x517c),
        );
        let angle = s0 * std::f32::consts::TAU;
        let orig = Vec3::from_array(self.origin);

        let pos = match self.motion {
            StatelessMotionKind::ShockwaveRing => {
                let r = self.base_radius + self.expansion_speed * t_local * (0.85 + 0.3 * s1);
                orig + Vec3::new(angle.cos() * r, (s2 - 0.5) * 0.15, angle.sin() * r)
            }
            StatelessMotionKind::RadialSparkBurst => {
                let elev = (s1 - 0.2) * std::f32::consts::FRAC_PI_2;
                let spd = self.expansion_speed * (0.4 + 0.8 * s2);
                let v0 = Vec3::new(
                    angle.cos() * elev.cos() * spd,
                    elev.sin() * spd + 2.0,
                    angle.sin() * elev.cos() * spd,
                );
                let mut p = orig
                    + v0 * t_local
                    + Vec3::new(0.0, 0.5 * self.gravity_y * t_local * t_local, 0.0);
                if p.y < 0.0 {
                    p.y = 0.0;
                }
                p
            }
            StatelessMotionKind::FlashPulse => {
                let r = self.base_radius * (1.0 - (u - 0.3).abs().min(1.0));
                orig + Vec3::new(angle.cos() * r * s1, (s2 - 0.5) * r, angle.sin() * r * s1)
            }
            StatelessMotionKind::MagicCircleSpin => {
                let spin = angle + t_local * 2.4;
                let r = self.base_radius * (0.85 + 0.15 * (spin * 6.0).sin());
                orig + Vec3::new(spin.cos() * r, 0.05 + u * 0.35 * s2, spin.sin() * r)
            }
            StatelessMotionKind::RisingEmbers => {
                let r = self.base_radius * s1.sqrt();
                let swirl = angle + t_local * 1.8;
                orig + Vec3::new(
                    swirl.cos() * r,
                    t_local * self.expansion_speed * (0.5 + s2),
                    swirl.sin() * r,
                )
            }
            StatelessMotionKind::ProjectileStreak => {
                let dist = t_local * self.expansion_speed * (0.7 + 0.3 * s1);
                orig + Vec3::new((s0 - 0.5) * 0.3, (s2 - 0.5) * 0.3, dist)
            }
            StatelessMotionKind::SpiralVortex => {
                let theta = angle + t_local * 5.2;
                let r = (self.base_radius * (1.0 - 0.55 * u) + 0.15 * s1).max(0.05);
                orig + Vec3::new(
                    theta.cos() * r,
                    u * self.expansion_speed * 0.6 + s2 * 0.2,
                    theta.sin() * r,
                )
            }
            StatelessMotionKind::HarmonicWave => {
                let r = self.base_radius + u * self.expansion_speed;
                let wave_y = (r * 3.5 - t_local * 10.0).sin() * 0.45 * (1.0 - u);
                orig + Vec3::new(angle.cos() * r, wave_y, angle.sin() * r)
            }
            StatelessMotionKind::CubicBezierPath => {
                let p0 = orig;
                let p1 = orig
                    + Vec3::new(
                        angle.cos() * self.base_radius,
                        2.5,
                        angle.sin() * self.base_radius,
                    );
                let p2 = orig
                    + Vec3::new(
                        -angle.cos() * self.base_radius,
                        1.5,
                        self.expansion_speed * 0.6,
                    );
                let p3 = orig + Vec3::new(0.0, 0.5, self.expansion_speed);
                let omt = 1.0 - u;
                p0 * (omt * omt * omt)
                    + p1 * (3.0 * omt * omt * u)
                    + p2 * (3.0 * omt * u * u)
                    + p3 * (u * u * u)
            }
            StatelessMotionKind::AttractorCollapse => {
                let r = self.base_radius * (1.0 - u * u) * (0.5 + 0.5 * s1);
                let swirl = angle + u * 4.5;
                orig + Vec3::new(swirl.cos() * r, (s2 - 0.5) * r, swirl.sin() * r)
            }
        };

        let mut color_hdr = [0.0f32; 4];
        for c in 0..4 {
            color_hdr[c] =
                self.color_start_hdr[c] + (self.color_end_hdr[c] - self.color_start_hdr[c]) * u;
        }
        let size = self.base_size * (1.0 - 0.65 * u).max(0.05);
        EvaluatedStatelessParticle {
            pos,
            size,
            color_hdr,
            alive: true,
        }
    }

    /// Evaluates all particles into caller-provided buffer (zero heap allocations on hot path).
    pub fn evaluate_batch(&self, time_s: f32, out: &mut Vec<EvaluatedStatelessParticle>) -> usize {
        out.clear();
        out.reserve(self.particle_count as usize);
        let mut alive = 0usize;
        for i in 0..self.particle_count {
            let p = self.evaluate_particle(i, time_s);
            if p.alive {
                alive += 1;
                out.push(p);
            }
        }
        alive
    }
}

/// Diagnostic advisor identifying whether an effect can run in zero-state `Stateless` mode (§5).
pub fn recommend_execution_mode(
    particle_budget: u32,
    uses_collisions: bool,
    uses_gameplay_events: bool,
    uses_fluid_or_attractors: bool,
) -> (VfxExecutionMode, &'static str) {
    if uses_gameplay_events {
        return (
            VfxExecutionMode::Hybrid,
            "Gameplay/audio events require CPU or Hybrid event buffer",
        );
    }
    if !uses_collisions && !uses_fluid_or_attractors && particle_budget <= 2048 {
        return (
            VfxExecutionMode::Stateless,
            "Analytical motion eligible for Stateless/Lightweight zero-state evaluation",
        );
    }
    if particle_budget >= 4096 {
        return (
            VfxExecutionMode::GpuSimulated,
            "High particle count benefits from persistent GPU compute simulation",
        );
    }
    (
        VfxExecutionMode::CpuSimulated,
        "Low-budget stateful effect runs efficiently on CPU SoA",
    )
}

// ============================================================================
// 3. COMPILER ATTRIBUTE TRIMMING — 32-BYTE COMPACT GPU LAYOUT (§7)
// ============================================================================

/// Bitmask of attributes actually read/written by an emitter's modules and renderers (§7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ParticleAttributeMask(pub u32);

impl ParticleAttributeMask {
    pub const POSITION: u32 = 1 << 0;
    pub const AGE_LIFE: u32 = 1 << 1;
    pub const VELOCITY: u32 = 1 << 2;
    pub const COLOR_HDR: u32 = 1 << 3;
    pub const SIZE: u32 = 1 << 4;
    pub const SEED: u32 = 1 << 5;
    pub const ROTATION: u32 = 1 << 6;
    pub const COLLISION_STATE: u32 = 1 << 7;

    pub fn simple_sprite() -> Self {
        Self(Self::POSITION | Self::AGE_LIFE | Self::COLOR_HDR | Self::SIZE | Self::SEED)
    }

    pub fn full_simulated() -> Self {
        Self(
            Self::POSITION
                | Self::AGE_LIFE
                | Self::VELOCITY
                | Self::COLOR_HDR
                | Self::SIZE
                | Self::SEED
                | Self::ROTATION
                | Self::COLLISION_STATE,
        )
    }

    pub fn requires_64b_layout(self) -> bool {
        (self.0 & (Self::VELOCITY | Self::COLLISION_STATE | Self::ROTATION)) != 0
    }

    pub fn stride_bytes(self) -> usize {
        if self.requires_64b_layout() {
            64
        } else {
            std::mem::size_of::<CompactGpuVfxParticle>()
        }
    }
}

/// 32-byte Attribute-Trimmed GPU particle (50% VRAM & bandwidth reduction vs 64-byte `GpuVfxParticle`, §7).
/// Packs HDR RGBA into 2x `u32` (4x `f16` via `half::f16`) and `size` + `life` into 2x `f16`!
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct CompactGpuVfxParticle {
    pub pos_age: [f32; 4],  // 16B: xyz = world pos, w = age_s
    pub color_rg_f16: u32,  //  4B: packed f16 R + f16 G (preserves full HDR dynamic range!)
    pub color_ba_f16: u32,  //  4B: packed f16 B + f16 A
    pub size_life_f16: u32, //  4B: packed f16 size + f16 lifetime_s
    pub seed_flags: u32,    //  4B: low 24 bits = seed, bit 31 = alive flag
}

impl CompactGpuVfxParticle {
    #[inline]
    pub fn pack(
        pos: [f32; 3],
        age: f32,
        life: f32,
        color_hdr: [f32; 4],
        size: f32,
        seed: u32,
        alive: bool,
    ) -> Self {
        let pack2 = |a: f32, b: f32| -> u32 {
            let ha = half::f16::from_f32(a).to_bits() as u32;
            let hb = half::f16::from_f32(b).to_bits() as u32;
            ha | (hb << 16)
        };
        Self {
            pos_age: [pos[0], pos[1], pos[2], age],
            color_rg_f16: pack2(color_hdr[0], color_hdr[1]),
            color_ba_f16: pack2(color_hdr[2], color_hdr[3]),
            size_life_f16: pack2(size, life),
            seed_flags: (seed & 0x00FF_FFFF) | if alive { 1u32 << 31 } else { 0 },
        }
    }

    #[inline]
    pub fn unpack_color_hdr(self) -> [f32; 4] {
        let r = half::f16::from_bits((self.color_rg_f16 & 0xFFFF) as u16).to_f32();
        let g = half::f16::from_bits((self.color_rg_f16 >> 16) as u16).to_f32();
        let b = half::f16::from_bits((self.color_ba_f16 & 0xFFFF) as u16).to_f32();
        let a = half::f16::from_bits((self.color_ba_f16 >> 16) as u16).to_f32();
        [r, g, b, a]
    }
}

// ============================================================================
// 4. UNIFIED MULTI-EMITTER GPU ARENA (SHARED SLAB ALLOCATOR, §6)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArenaEmitterSlice {
    pub emitter_handle: u32,
    pub particle_offset: u32,
    pub particle_capacity: u32,
    pub active_count: u32,
    pub pipeline_hash: u64,
    pub material_id: u32,
}

/// Sub-allocates hundreds/thousands of concurrent emitters inside ONE shared GPU particle arena (§6),
/// eliminating per-effect Vulkan buffer creation and enabling batched pipeline-grouped dispatch!
#[derive(Debug, Clone)]
pub struct MultiEmitterGpuArena {
    pub total_capacity: u32,
    next_handle: u32,
    bump_cursor: u32,
    free_slices: Vec<(u32, u32)>, // (offset, capacity)
    pub active_slices: BTreeMap<u32, ArenaEmitterSlice>,
}

impl MultiEmitterGpuArena {
    pub fn new(total_capacity: u32) -> Self {
        Self {
            total_capacity: total_capacity.max(1024),
            next_handle: 1,
            bump_cursor: 0,
            free_slices: Vec::new(),
            active_slices: BTreeMap::new(),
        }
    }

    /// Allocates a particle slice for a new emitter (reusing freed slabs first — zero GPU realloc!).
    pub fn allocate_emitter(
        &mut self,
        requested: u32,
        pipeline_hash: u64,
        material_id: u32,
    ) -> Option<ArenaEmitterSlice> {
        let cap = requested.max(64).next_power_of_two();
        let offset = if let Some(idx) = self.free_slices.iter().position(|&(_, c)| c >= cap) {
            let (off, _) = self.free_slices.swap_remove(idx);
            off
        } else if self.bump_cursor.saturating_add(cap) <= self.total_capacity {
            let off = self.bump_cursor;
            self.bump_cursor += cap;
            off
        } else {
            return None;
        };

        let handle = self.next_handle;
        self.next_handle += 1;
        let slice = ArenaEmitterSlice {
            emitter_handle: handle,
            particle_offset: offset,
            particle_capacity: cap,
            active_count: requested,
            pipeline_hash,
            material_id,
        };
        self.active_slices.insert(handle, slice);
        Some(slice)
    }

    pub fn release_emitter(&mut self, handle: u32) -> bool {
        if let Some(slice) = self.active_slices.remove(&handle) {
            self.free_slices
                .push((slice.particle_offset, slice.particle_capacity));
            true
        } else {
            false
        }
    }

    /// Groups active emitters by `(pipeline_hash, material_id)` to minimize Vulkan state switches (§6).
    pub fn grouped_dispatch_batches(&self) -> BTreeMap<(u64, u32), Vec<ArenaEmitterSlice>> {
        let mut map: BTreeMap<(u64, u32), Vec<ArenaEmitterSlice>> = BTreeMap::new();
        for s in self.active_slices.values() {
            map.entry((s.pipeline_hash, s.material_id))
                .or_default()
                .push(*s);
        }
        map
    }

    pub fn total_active_particles(&self) -> u32 {
        self.active_slices.values().map(|s| s.active_count).sum()
    }
}

// ============================================================================
// 5. EFFECT TYPES, QUALITY PROFILES & HYSTERESIS BUDGET CONTROLLER (§35, §42, §81)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EffectTypeCategory {
    HeroAbility,
    Cinematic,
    CombatImpact,
    PersistentAura,
    Projectile,
    Ambient,
    CrowdEffect,
    Weather,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum QualityTier {
    Low,
    Medium,
    High,
    Ultra,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct QualityProfileOverride {
    pub tier: QualityTier,
    pub particle_density_scale: f32,
    pub geometry_lod_bias: u8,
    pub enable_lights: bool,
    pub enable_distortion: bool,
    pub enable_secondary_layers: bool,
}

impl QualityProfileOverride {
    pub fn standard_profiles() -> [Self; 4] {
        [
            Self {
                tier: QualityTier::Low,
                particle_density_scale: 0.35,
                geometry_lod_bias: 2,
                enable_lights: false,
                enable_distortion: false,
                enable_secondary_layers: false,
            },
            Self {
                tier: QualityTier::Medium,
                particle_density_scale: 0.65,
                geometry_lod_bias: 1,
                enable_lights: true,
                enable_distortion: false,
                enable_secondary_layers: true,
            },
            Self {
                tier: QualityTier::High,
                particle_density_scale: 1.0,
                geometry_lod_bias: 0,
                enable_lights: true,
                enable_distortion: true,
                enable_secondary_layers: true,
            },
            Self {
                tier: QualityTier::Ultra,
                particle_density_scale: 1.35,
                geometry_lod_bias: 0,
                enable_lights: true,
                enable_distortion: true,
                enable_secondary_layers: true,
            },
        ]
    }
}

/// Hysteresis-guarded Dynamic Budget Controller protecting Hero Abilities from frame spikes (§42).
#[derive(Debug, Clone)]
pub struct DynamicVfxBudgetController {
    pub target_gpu_ms: f32,
    pub current_tier: QualityTier,
    over_budget_frames: u32,
    under_budget_frames: u32,
    pub hysteresis_frames: u32,
}

impl Default for DynamicVfxBudgetController {
    fn default() -> Self {
        Self {
            target_gpu_ms: 4.0,
            current_tier: QualityTier::High,
            over_budget_frames: 0,
            under_budget_frames: 0,
            hysteresis_frames: 15,
        }
    }
}

impl DynamicVfxBudgetController {
    pub fn update(&mut self, measured_vfx_gpu_ms: f32) -> QualityTier {
        if measured_vfx_gpu_ms > self.target_gpu_ms * 1.15 {
            self.over_budget_frames += 1;
            self.under_budget_frames = 0;
            if self.over_budget_frames >= self.hysteresis_frames {
                self.over_budget_frames = 0;
                self.current_tier = match self.current_tier {
                    QualityTier::Ultra => QualityTier::High,
                    QualityTier::High => QualityTier::Medium,
                    QualityTier::Medium | QualityTier::Low => QualityTier::Low,
                };
            }
        } else if measured_vfx_gpu_ms < self.target_gpu_ms * 0.70 {
            self.under_budget_frames += 1;
            self.over_budget_frames = 0;
            if self.under_budget_frames >= self.hysteresis_frames * 2 {
                self.under_budget_frames = 0;
                self.current_tier = match self.current_tier {
                    QualityTier::Low => QualityTier::Medium,
                    QualityTier::Medium => QualityTier::High,
                    QualityTier::High | QualityTier::Ultra => QualityTier::Ultra,
                };
            }
        }
        self.current_tier
    }

    /// Hero abilities & Cinematics never drop below High even under heavy crowd pressure (§42).
    pub fn effective_tier_for(&self, category: EffectTypeCategory) -> QualityTier {
        match category {
            EffectTypeCategory::HeroAbility | EffectTypeCategory::Cinematic => {
                match self.current_tier {
                    QualityTier::Ultra => QualityTier::Ultra,
                    _ => QualityTier::High,
                }
            }
            _ => self.current_tier,
        }
    }
}

// ============================================================================
// 6. CINEMATIC IMPACT SYSTEM (§96) & 14-SURFACE-AWARE VFX ROUTER (§97)
// ============================================================================

/// Generic audiovisual cinematic impact event decoupled from authoritative combat logic (§96).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CinematicImpactSpec {
    pub world_pos: [f32; 3],
    pub normal: [f32; 3],
    pub impulse_strength: f32, // 0.0..1.0+
    pub camera_shake_amplitude: f32,
    pub hit_stop_s: f32,
    pub time_dilation_scale: f32,
    pub time_dilation_duration_s: f32,
    pub impact_flash_intensity: f32,
    pub stylized_impact_frames: u8,
    pub primary_vfx_id: String,
    pub decal_material_id: Option<String>,
    pub audio_event_id: Option<String>,
}

/// 14 physical surface families for force/angle-aware VFX routing (§97).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VfxPhysicalSurface {
    Metal,
    Wood,
    Glass,
    Concrete,
    Asphalt,
    Ground,
    Sand,
    Grass,
    Water,
    Ice,
    Snow,
    Plastic,
    Fabric,
    Custom(u16),
}

impl VfxPhysicalSurface {
    pub fn resolve_impact_vfx(self, impulse: f32, impact_angle_deg: f32) -> CinematicImpactSpec {
        let strength = impulse.clamp(0.1, 3.0);
        let grazing = impact_angle_deg < 25.0;
        let (vfx_id, audio_id, flash) = match self {
            Self::Metal => ("rde.official.vfx.metal_sparks", "sfx.impact.metal", 1.2),
            Self::Wood => ("rde.official.vfx.wood_impact", "sfx.impact.wood", 0.4),
            Self::Glass => ("rde.official.vfx.glass_impact", "sfx.impact.glass", 0.9),
            Self::Concrete | Self::Asphalt => {
                ("rde.official.vfx.stone_impact", "sfx.impact.stone", 0.6)
            }
            Self::Ground | Self::Sand => {
                ("rde.official.vfx.impact_dust", "sfx.impact.ground", 0.35)
            }
            Self::Grass => ("rde.official.vfx.dust_ring", "sfx.impact.foliage", 0.25),
            Self::Water => ("rde.official.vfx.water_splash", "sfx.impact.water", 0.3),
            Self::Ice => ("rde.official.vfx.ice_shard_burst", "sfx.impact.ice", 0.8),
            Self::Snow => ("rde.official.vfx.snow_burst", "sfx.impact.snow", 0.2),
            Self::Plastic | Self::Fabric => ("rde.official.vfx.thin_smoke", "sfx.impact.soft", 0.2),
            Self::Custom(_) => (
                "rde.official.vfx.heavy_punch_impact",
                "sfx.impact.generic",
                0.8,
            ),
        };
        CinematicImpactSpec {
            world_pos: [0.0, 0.0, 0.0],
            normal: [0.0, 1.0, 0.0],
            impulse_strength: strength,
            camera_shake_amplitude: if grazing {
                0.15 * strength
            } else {
                0.45 * strength
            },
            hit_stop_s: if strength > 1.2 { 0.055 } else { 0.0 },
            time_dilation_scale: if strength > 1.8 { 0.35 } else { 1.0 },
            time_dilation_duration_s: if strength > 1.8 { 0.18 } else { 0.0 },
            impact_flash_intensity: flash * strength,
            stylized_impact_frames: if strength > 1.8 { 2 } else { 0 },
            primary_vfx_id: vfx_id.to_string(),
            decal_material_id: Some("rde.official.vfx_material.dissolve_burn".to_string()),
            audio_event_id: Some(audio_id.to_string()),
        }
    }
}

// ============================================================================
// 8. DRAGONFX 3.0: HALF-RES FILL-RATE CLASSIFICATION & BILATERAL UPSAMPLE (§18)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ParticleResolutionTier {
    FullRes,
    HalfResBilateral,
}

/// Policy for classifying large fill-rate-bound soft particles (smoke, fog, plumes)
/// onto a half-resolution offscreen target with depth-aware bilateral upsampling.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct HalfResVfxConfig {
    pub enabled: bool,
    /// Minimum world/screen particle radius that qualifies for half-res rendering.
    pub min_screen_coverage_px: f32,
    /// Depth discontinuity threshold for bilateral upsample edge preservation.
    pub bilateral_depth_sigma: f32,
}

impl Default for HalfResVfxConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            min_screen_coverage_px: 48.0,
            bilateral_depth_sigma: 0.015,
        }
    }
}

impl HalfResVfxConfig {
    pub fn classify(
        &self,
        screen_radius_px: f32,
        is_soft_volumetric: bool,
        is_hero_sharp: bool,
    ) -> ParticleResolutionTier {
        if !self.enabled || is_hero_sharp {
            return ParticleResolutionTier::FullRes;
        }
        if is_soft_volumetric && screen_radius_px >= self.min_screen_coverage_px {
            ParticleResolutionTier::HalfResBilateral
        } else {
            ParticleResolutionTier::FullRes
        }
    }
}

/// Verifiable per-frame particle counters (§18: live vs visible vs rendered).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct VfxFrameCounters {
    pub live_particles: u32,
    pub visible_particles: u32,
    pub rendered_particles: u32,
    pub full_res_particles: u32,
    pub half_res_particles: u32,
    pub gpu_sim_ms: f32,
    pub gpu_render_ms: f32,
}

/// Depth-aware 2x2 bilateral upsample shader for half-resolution soft particles (validated via naga).
pub const HALF_RES_BILATERAL_UPSAMPLE_WGSL: &str = r#"
struct UpsampleUniforms {
    full_size: vec4<f32>, // (w, h, 1/w, 1/h)
    depth_sigma: vec4<f32>, // x = sigma
};

@group(0) @binding(0) var<uniform> u: UpsampleUniforms;
@group(0) @binding(1) var half_vfx_tex: texture_2d<f32>;
@group(0) @binding(2) var half_depth_tex: texture_2d<f32>;
@group(0) @binding(3) var full_depth_tex: texture_2d<f32>;
@group(0) @binding(4) var full_out: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8, 1)
fn bilateral_upsample_vfx(@builtin(global_invocation_id) gid: vec3<u32>) {
    let fw = u32(u.full_size.x);
    let fh = u32(u.full_size.y);
    if (gid.x >= fw || gid.y >= fh) {
        return;
    }
    let pix = vec2<i32>(i32(gid.x), i32(gid.y));
    let full_d = textureLoad(full_depth_tex, pix, 0).x;
    let hw = max(1i, i32(fw / 2u));
    let hh = max(1i, i32(fh / 2u));
    let base_h = vec2<i32>(i32(gid.x / 2u), i32(gid.y / 2u));
    let inv_sigma = 1.0 / max(u.depth_sigma.x, 1e-4);

    var acc = vec4<f32>(0.0);
    var wsum = 0.0;
    for (var dy = 0i; dy <= 1i; dy = dy + 1i) {
        for (var dx = 0i; dx <= 1i; dx = dx + 1i) {
            let hp = vec2<i32>(clamp(base_h.x + dx, 0i, hw - 1i), clamp(base_h.y + dy, 0i, hh - 1i));
            let hd = textureLoad(half_depth_tex, hp, 0).x;
            let hc = textureLoad(half_vfx_tex, hp, 0);
            let dz = abs(full_d - hd) * inv_sigma;
            let w = exp(-dz * dz);
            acc = acc + hc * w;
            wsum = wsum + w;
        }
    }
    let out_col = select(vec4<f32>(0.0), acc / max(wsum, 1e-5), wsum > 1e-5);
    textureStore(full_out, pix, out_col);
}
"#;

/// Mandato 30 §15 (WS10): WGSL Compute Shader for GPU Particle Simulation with 3D Curl-Noise
/// Turbulence, Vortex Angular Force, SDF Sphere/Plane Collision Bounce, and Sub-Emitter Trigger Counter.
pub const DRAGONFX_CURL_SDF_SIM_WGSL: &str = r#"
struct SimParticleGpu {
    pos_age: vec4<f32>,      // xyz = pos, w = age_s
    vel_life: vec4<f32>,     // xyz = vel, w = lifetime_s
    // x = dt, y = curl_strength, z = vortex_strength, w = bounce_restitution
    forces_dt: vec4<f32>,
    // xyz = sdf_sphere_center, w = sdf_sphere_radius (ground plane at y = 0)
    sdf_collider: vec4<f32>,
    // x = alive (1/0), y = collided_subemitter_event (1/0)
    out_flags: vec4<u32>,
};

@group(0) @binding(0) var<storage, read_write> particles: array<SimParticleGpu>;

fn pseudo_curl(p: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        sin(p.y * 2.1 + p.z * 1.3),
        cos(p.z * 1.9 - p.x * 1.7),
        sin(p.x * 2.3 - p.y * 1.5)
    );
}

@compute @workgroup_size(64)
fn dragonfx_curl_sdf_sim_main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= arrayLength(&particles)) { return; }
    var p = particles[id.x];
    let dt = p.forces_dt.x;
    let new_age = p.pos_age.w + dt;
    if (new_age >= p.vel_life.w) {
        particles[id.x].out_flags = vec4<u32>(0u, 0u, 0u, 0u);
        return;
    }
    var vel = p.vel_life.xyz;
    var pos = p.pos_age.xyz;

    // 1. Curl-noise divergence-free turbulence + Y-axis vortex + gravity
    let curl = pseudo_curl(pos) * p.forces_dt.y;
    let vortex = vec3<f32>(-pos.z, 0.0, pos.x) * p.forces_dt.z;
    vel = vel + (curl + vortex + vec3<f32>(0.0, -9.81, 0.0)) * dt;
    pos = pos + vel * dt;

    var collided = 0u;
    let rest = clamp(p.forces_dt.w, 0.0, 1.0);

    // 2. Ground plane SDF (y = 0)
    if (pos.y < 0.0) {
        pos.y = 0.0;
        if (vel.y < 0.0) {
            vel.y = -vel.y * rest;
            collided = 1u;
        }
    }

    // 3. Sphere obstacle SDF
    let to_p = pos - p.sdf_collider.xyz;
    let dist = length(to_p);
    let rad = p.sdf_collider.w;
    if (rad > 0.0 && dist < rad) {
        let n = select(vec3<f32>(0.0, 1.0, 0.0), to_p / max(dist, 1e-4), dist > 1e-4);
        pos = p.sdf_collider.xyz + n * rad;
        let vn = dot(vel, n);
        if (vn < 0.0) {
            vel = vel - (1.0 + rest) * vn * n;
            collided = 1u;
        }
    }

    particles[id.x].pos_age = vec4<f32>(pos, new_age);
    particles[id.x].vel_life = vec4<f32>(vel, p.vel_life.w);
    particles[id.x].out_flags = vec4<u32>(1u, collided, 0u, 0u);
}
"#;

// ============================================================================
// 10. MANDATO 31 WS14 — DRAGONFX GPU BITONIC DEPTH SORT, THERMAL VORTICITY
//     BUOYANCY, SHOCKWAVE REFRACTION & PARTICLE SHADOW TRANSMITTANCE
// ============================================================================

/// WGSL Compute Shader executing full in-workgroup Bitonic Back-to-Front Depth Sorting (`N <= 64`)
/// for translucent smoke/fire/ribbon particles (`WS14`, validated via naga & real RTX 5060 Ti GPU readback).
pub const DRAGONFX_BITONIC_SORT_WGSL: &str = r#"
struct DepthIndexPair {
    depth: f32,
    particle_idx: u32,
    _pad0: u32,
    _pad1: u32,
};

@group(0) @binding(0) var<storage, read_write> pairs: array<DepthIndexPair>;
// Keep the workgroup type distinct from the explicitly laid out storage struct.
var<workgroup> shared_pairs: array<vec4<u32>, 64>;

@compute @workgroup_size(64)
fn dragonfx_bitonic_sort_main(@builtin(local_invocation_id) lid: vec3<u32>) {
    let n = min(arrayLength(&pairs), 64u);
    let i = lid.x;
    if (i < n) {
        let pair = pairs[i];
        shared_pairs[i] = vec4<u32>(bitcast<u32>(pair.depth), pair.particle_idx, pair._pad0, pair._pad1);
    } else {
        // Pad out-of-range slots with -1.0 depth so back-to-front descending sort places them at the end!
        shared_pairs[i] = vec4<u32>(bitcast<u32>(-1.0f), 0xFFFFFFFFu, 0u, 0u);
    }
    workgroupBarrier();

    // Full 64-element descending (back-to-front: largest camera distance first!) Bitonic network
    var k = 2u;
    loop {
        if (k > 64u) { break; }
        var j = k >> 1u;
        loop {
            if (j == 0u) { break; }
            let ixj = i ^ j;
            if (ixj > i) {
                let ascending_block = (i & k) != 0u;
                let di = bitcast<f32>(shared_pairs[i].x);
                let dx = bitcast<f32>(shared_pairs[ixj].x);
                // Descending overall order: when !ascending_block we want di >= dx
                let need_swap = select(di < dx, di > dx, ascending_block);
                if (need_swap) {
                    let tmp = shared_pairs[i];
                    shared_pairs[i] = shared_pairs[ixj];
                    shared_pairs[ixj] = tmp;
                }
            }
            workgroupBarrier();
            j = j >> 1u;
        }
        k = k << 1u;
    }

    if (i < n) {
        let pair = shared_pairs[i];
        pairs[i] = DepthIndexPair(bitcast<f32>(pair.x), pair.y, pair.z, pair.w);
    }
}
"#;

/// Evaluates thermal fire/smoke buoyancy + vorticity confinement acceleration (`WS14`).
#[inline]
pub fn evaluate_thermal_vorticity_buoyancy(
    temperature_k: f32,
    ambient_k: f32,
    vorticity_curl: [f32; 3],
    confinement_eps: f32,
) -> [f32; 3] {
    let buoy = ((temperature_k - ambient_k) / ambient_k.max(200.0)).max(-0.5) * 9.81 * 0.65;
    [
        vorticity_curl[0] * confinement_eps,
        buoy + vorticity_curl[1] * confinement_eps,
        vorticity_curl[2] * confinement_eps,
    ]
}

/// Evaluates radial shockwave screen-space UV refraction offset (`WS14`).
#[inline]
pub fn evaluate_shockwave_refraction_uv(
    uv: [f32; 2],
    center_uv: [f32; 2],
    radius_uv: f32,
    thickness_uv: f32,
    strength: f32,
) -> [f32; 2] {
    let dx = uv[0] - center_uv[0];
    let dy = uv[1] - center_uv[1];
    let r = (dx * dx + dy * dy).sqrt().max(1e-5);
    let band = (1.0 - ((r - radius_uv).abs() / thickness_uv.max(0.005))).clamp(0.0, 1.0);
    let wave = (band * std::f32::consts::PI).sin() * strength;
    [uv[0] + (dx / r) * wave, uv[1] + (dy / r) * wave]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shaders::compile_wgsl_to_spirv;

    #[test]
    fn half_res_bilateral_upsample_compiles_and_classifies() {
        let spv = compile_wgsl_to_spirv(
            HALF_RES_BILATERAL_UPSAMPLE_WGSL,
            "bilateral_upsample_vfx",
            naga::ShaderStage::Compute,
        )
        .expect("HALF_RES_BILATERAL_UPSAMPLE_WGSL must compile via naga");
        assert!(!spv.is_empty());

        let cfg = HalfResVfxConfig::default();
        assert_eq!(
            cfg.classify(96.0, true, false),
            ParticleResolutionTier::HalfResBilateral
        );
        assert_eq!(
            cfg.classify(96.0, true, true),
            ParticleResolutionTier::FullRes
        );
        assert_eq!(
            cfg.classify(12.0, true, false),
            ParticleResolutionTier::FullRes
        );
    }

    #[test]
    fn compact_32b_particle_preserves_hdr_and_halves_vram() {
        assert_eq!(std::mem::size_of::<CompactGpuVfxParticle>(), 32);
        let p = CompactGpuVfxParticle::pack(
            [1.0, 2.0, 3.0],
            0.5,
            2.0,
            [6.0, 1.5, 0.25, 0.9],
            0.12,
            77,
            true,
        );
        let c = p.unpack_color_hdr();
        assert!((c[0] - 6.0).abs() < 0.02);
        assert!((c[1] - 1.5).abs() < 0.02);
        assert_eq!(ParticleAttributeMask::simple_sprite().stride_bytes(), 32);
        assert_eq!(ParticleAttributeMask::full_simulated().stride_bytes(), 64);
    }

    #[test]
    fn stateless_vfx_evaluates_deterministically_with_zero_state() {
        let sys = StatelessVfxSystem::default();
        let mut buf = Vec::new();
        let alive = sys.evaluate_batch(0.25, &mut buf);
        assert_eq!(alive, 128);
        assert_eq!(sys.evaluate_batch(1.5, &mut buf), 0); // past duration
        let (mode, _) = recommend_execution_mode(256, false, false, false);
        assert_eq!(mode, VfxExecutionMode::Stateless);
    }

    #[test]
    fn multi_emitter_arena_suballocates_and_batches_1000_emitters() {
        let mut arena = MultiEmitterGpuArena::new(1_000_000);
        let mut handles = Vec::new();
        for i in 0..1000u32 {
            let s = arena
                .allocate_emitter(128, (i % 4) as u64, i % 8)
                .expect("slab");
            handles.push(s.emitter_handle);
        }
        assert_eq!(arena.total_active_particles(), 128_000);
        let batches = arena.grouped_dispatch_batches();
        assert!(
            batches.len() <= 32,
            "1000 emitters grouped into <=32 pipeline/material batches"
        );
        assert!(arena.release_emitter(handles[0]));
        assert!(arena.allocate_emitter(128, 0, 0).is_some());
    }

    #[test]
    fn dynamic_budget_hysteresis_protects_hero_abilities() {
        let mut ctrl = DynamicVfxBudgetController {
            target_gpu_ms: 4.0,
            hysteresis_frames: 3,
            ..Default::default()
        };
        for _ in 0..6 {
            ctrl.update(9.0);
        }
        assert_eq!(ctrl.current_tier, QualityTier::Low);
        assert_eq!(
            ctrl.effective_tier_for(EffectTypeCategory::Ambient),
            QualityTier::Low
        );
        assert_eq!(
            ctrl.effective_tier_for(EffectTypeCategory::HeroAbility),
            QualityTier::High
        );
    }

    #[test]
    fn certified_100_plus_distinct_vfx_presets_and_curl_sdf_spirv() {
        let spv = compile_wgsl_to_spirv(
            DRAGONFX_CURL_SDF_SIM_WGSL,
            "dragonfx_curl_sdf_sim_main",
            naga::ShaderStage::Compute,
        )
        .expect("DRAGONFX_CURL_SDF_SIM_WGSL must compile to SPIR-V");
        assert!(!spv.is_empty());

        let (descriptors, systems) =
            crate::niagara::preset_catalog::build_complete_vfx_preset_catalog();
        assert!(
            descriptors.len() >= 100 && systems.len() >= 100,
            "Mandato 30 §15 requires >= 100 presets, got {}",
            systems.len()
        );

        // Verify all 8 categories are populated and physical kinematic signatures (ignoring color!)
        // span >= 95 genuinely distinct simulation parameter combinations!
        let mut categories = std::collections::HashSet::new();
        let mut kinematic_signatures = std::collections::HashSet::new();
        for d in descriptors.values() {
            categories.insert(d.category);
        }
        assert_eq!(categories.len(), 8);
        for sys in &systems {
            let e = &sys.emitters[0];
            let sig = format!(
                "{:?}:{:?}:{}:{:.1}:{}:{:.2}:{:.2}:{:.2}:{:.1}:{:.2}:{:.2}:{:?}",
                e.topology,
                e.blend_mode,
                sys.emitters.len(),
                e.spawn_rate,
                e.burst_count,
                e.lifetime,
                e.initial_velocity.y,
                e.velocity_spread.x,
                e.gravity.y,
                e.start_size,
                e.end_size,
                e.modules
            );
            kinematic_signatures.insert(sig);
        }
        assert!(
            kinematic_signatures.len() >= 100,
            "VFX presets must have >= 100 genuinely distinct non-color kinematic signatures, got {}",
            kinematic_signatures.len()
        );
    }
}
