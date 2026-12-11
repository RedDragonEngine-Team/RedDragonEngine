//! Niagara-style Modular Particle VFX System Facade (`engine_render::particles`).
//! Bridges legacy `ParticleEmitterConfig` burst/looping emitters cleanly alongside the unified
//! SoA-backed `VfxController` (`engine_render::niagara::VfxController`) and exposes dual
//! Alpha + Order-Independent Additive Vulkan batch generation!

use crate::niagara::geometry_vfx::vfx_shader_mode;
use crate::niagara::soa_sim::FastRng;
use engine_core::mesh::{MeshData, Vertex};
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParticleEmitterConfig {
    pub name: String,
    pub position: Vec3,
    pub spawn_rate: f32,
    pub max_particles: usize,
    pub lifetime: f32,
    pub initial_velocity: Vec3,
    pub velocity_spread: Vec3,
    pub gravity: Vec3,
    pub drag: f32,
    pub start_size: f32,
    pub end_size: f32,
    pub start_color: [f32; 4],
    pub end_color: [f32; 4],
    pub active: bool,
}

impl Default for ParticleEmitterConfig {
    fn default() -> Self {
        Self {
            name: "NiagaraFire".into(),
            position: Vec3::new(0.0, 0.5, 0.0),
            spawn_rate: 45.0,
            max_particles: 256,
            lifetime: 1.6,
            initial_velocity: Vec3::new(0.0, 2.2, 0.0),
            velocity_spread: Vec3::new(0.6, 0.4, 0.6),
            gravity: Vec3::new(0.0, 0.4, 0.0),
            drag: 0.35,
            start_size: 0.22,
            end_size: 0.02,
            start_color: [1.0, 0.55, 0.12, 0.95],
            end_color: [0.25, 0.08, 0.04, 0.0],
            active: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Particle {
    pub position: Vec3,
    pub velocity: Vec3,
    pub age: f32,
    pub lifetime: f32,
}

pub struct NiagaraSystem {
    pub emitters: Vec<(ParticleEmitterConfig, Vec<Particle>, f32)>,
    pub vfx: crate::niagara::VfxController,
    rng: FastRng,
}

impl Default for NiagaraSystem {
    fn default() -> Self {
        Self::new()
    }
}

impl NiagaraSystem {
    pub fn new() -> Self {
        Self {
            emitters: Vec::new(),
            vfx: crate::niagara::VfxController::default(),
            rng: FastRng::new(0xA5A5_1337),
        }
    }

    pub fn add_emitter(&mut self, cfg: ParticleEmitterConfig) {
        self.emitters.push((cfg, Vec::new(), 0.0));
    }

    pub fn total_particles(&self) -> usize {
        let legacy: usize = self.emitters.iter().map(|(_, p, _)| p.len()).sum();
        legacy + self.vfx.total_particles()
    }

    pub fn update(&mut self, dt: f32) {
        self.update_with_camera(dt, Vec3::ZERO);
    }

    pub fn update_with_camera(&mut self, dt: f32, camera_pos: Vec3) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let dt = dt.clamp(0.0, 0.1);
        self.vfx.update(dt, camera_pos);
        for (cfg, particles, accum) in &mut self.emitters {
            if cfg.active && cfg.spawn_rate > 0.0 {
                *accum += cfg.spawn_rate * dt;
                while *accum >= 1.0 && particles.len() < cfg.max_particles {
                    *accum -= 1.0;
                    let jitter = Vec3::new(
                        self.rng.range(-1.0, 1.0) * cfg.velocity_spread.x,
                        self.rng.range(-1.0, 1.0) * cfg.velocity_spread.y,
                        self.rng.range(-1.0, 1.0) * cfg.velocity_spread.z,
                    );
                    particles.push(Particle {
                        position: cfg.position,
                        velocity: cfg.initial_velocity + jitter,
                        age: 0.0,
                        lifetime: (cfg.lifetime * self.rng.range(0.8, 1.2)).max(0.05),
                    });
                }
            }
            let damp = (1.0 - cfg.drag * dt).clamp(0.0, 1.0);
            let mut i = 0;
            while i < particles.len() {
                particles[i].age += dt;
                if particles[i].age >= particles[i].lifetime || !particles[i].position.is_finite() {
                    particles.swap_remove(i);
                } else {
                    let next_vel = (particles[i].velocity + cfg.gravity * dt) * damp;
                    particles[i].velocity = next_vel;
                    particles[i].position += next_vel * dt;
                    i += 1;
                }
            }
        }
        // Auto-prune exhausted one-shot emitters (`!active && particles.is_empty()`)
        self.emitters
            .retain(|(cfg, particles, _)| cfg.active || !particles.is_empty());
    }

    /// Builds separated `(alpha_mesh, additive_mesh)` for the dual Depth-Read-Only Vulkan VFX pipelines!
    pub fn build_dual_vfx_meshes(
        &self,
        cam_pos: Vec3,
        cam_right: Vec3,
        cam_up: Vec3,
    ) -> (MeshData, MeshData) {
        let est = self.total_particles();
        let mut alpha_v = Vec::with_capacity((est / 2 + 16) * 4);
        let mut alpha_i = Vec::with_capacity((est / 2 + 16) * 6);
        let mut add_v = Vec::with_capacity((est + 16) * 4);
        let mut add_i = Vec::with_capacity((est + 16) * 6);

        for (cfg, particles, _) in &self.emitters {
            let is_fire = cfg.name.contains("Fire") || cfg.name.contains("Brazier");
            let mode = if is_fire {
                vfx_shader_mode::REALISTIC_FIRE
            } else {
                vfx_shader_mode::SPARK_STREAK
            };
            for (pi, p) in particles.iter().enumerate() {
                let t = (p.age / p.lifetime.max(0.001)).clamp(0.0, 1.0);
                let size = cfg.start_size + (cfg.end_size - cfg.start_size) * t;
                let color = [
                    cfg.start_color[0] + (cfg.end_color[0] - cfg.start_color[0]) * t,
                    cfg.start_color[1] + (cfg.end_color[1] - cfg.start_color[1]) * t,
                    cfg.start_color[2] + (cfg.end_color[2] - cfg.start_color[2]) * t,
                    cfg.start_color[3] + (cfg.end_color[3] - cfg.start_color[3]) * t,
                ];
                let r = cam_right * size;
                let u = cam_up * size;
                let base = add_v.len() as u32;
                let nrm = [mode, 2.2, (pi & 31) as f32 / 31.0];
                for (pos, uv) in [
                    (p.position - r - u, [0.0, 1.0]),
                    (p.position + r - u, [1.0, 1.0]),
                    (p.position + r + u, [1.0, 0.0]),
                    (p.position - r + u, [0.0, 0.0]),
                ] {
                    add_v.push(Vertex {
                        position: pos.to_array(),
                        normal: nrm,
                        uv,
                        color,
                    });
                }
                add_i.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
            }
        }

        self.vfx.append_alpha_and_additive_batches(
            cam_pos,
            cam_right,
            cam_up,
            &mut alpha_v,
            &mut alpha_i,
            &mut add_v,
            &mut add_i,
        );
        (
            MeshData::new("NiagaraAlphaBatch", alpha_v, alpha_i),
            MeshData::new("NiagaraAdditiveBatch", add_v, add_i),
        )
    }

    /// Legacy single-mesh builder (merges Alpha + Additive batches for backward compatibility).
    pub fn build_billboard_mesh(&self, cam_right: Vec3, cam_up: Vec3) -> MeshData {
        let (mut a, b) = self.build_dual_vfx_meshes(Vec3::new(0.0, 2.0, 6.0), cam_right, cam_up);
        let base = a.vertices.len() as u32;
        a.vertices.extend(b.vertices);
        a.indices.extend(b.indices.into_iter().map(|i| base + i));
        a.name = "NiagaraBillboards".into();
        a
    }
}
