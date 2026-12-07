//! Niagara-style Modular Particle VFX System.
//! Supports modular emitters (spawn rate, burst, velocity cone, gravity, drag, curl turbulence,
//! size & color over lifetime) and generates billboard geometry ready for Vulkan rendering.

use engine_core::mesh::{MeshData, Vertex};
use glam::Vec3;
use rand::Rng;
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
        self.vfx.update(dt, camera_pos);
        let mut rng = rand::thread_rng();
        for (cfg, particles, accum) in &mut self.emitters {
            if cfg.active && cfg.spawn_rate > 0.0 {
                *accum += cfg.spawn_rate * dt;
                while *accum >= 1.0 && particles.len() < cfg.max_particles {
                    *accum -= 1.0;
                    let jitter = Vec3::new(
                        rng.gen_range(-1.0..=1.0) * cfg.velocity_spread.x,
                        rng.gen_range(-1.0..=1.0) * cfg.velocity_spread.y,
                        rng.gen_range(-1.0..=1.0) * cfg.velocity_spread.z,
                    );
                    particles.push(Particle {
                        position: cfg.position,
                        velocity: cfg.initial_velocity + jitter,
                        age: 0.0,
                        lifetime: cfg.lifetime * rng.gen_range(0.8..=1.2),
                    });
                }
            }

            for p in particles.iter_mut() {
                p.age += dt;
                p.velocity += cfg.gravity * dt;
                p.velocity *= (1.0 - cfg.drag * dt).clamp(0.0, 1.0);
                p.position += p.velocity * dt;
            }
            particles.retain(|p| p.age < p.lifetime);
        }
    }

    /// Build camera-facing billboard mesh for all live particles (pre-sized buffers for zero reallocation!).
    pub fn build_billboard_mesh(&self, cam_right: Vec3, cam_up: Vec3) -> MeshData {
        let est = self.total_particles();
        let mut vertices = Vec::with_capacity(est * 4);
        let mut indices = Vec::with_capacity(est * 6);

        for (cfg, particles, _) in &self.emitters {
            for p in particles {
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
                let base = vertices.len() as u32;
                let corners = [
                    (p.position - r - u, [0.0, 1.0]),
                    (p.position + r - u, [1.0, 1.0]),
                    (p.position + r + u, [1.0, 0.0]),
                    (p.position - r + u, [0.0, 0.0]),
                ];
                for (pos, uv) in corners {
                    vertices.push(Vertex {
                        position: pos.to_array(),
                        normal: [0.0, 1.0, 0.0],
                        uv,
                        color,
                    });
                }
                indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
            }
        }
        self.vfx.append_billboards(cam_right, cam_up, &mut vertices, &mut indices);
        MeshData::new("NiagaraBillboards", vertices, indices)
    }
}
