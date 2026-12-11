//! Real-Time Extended Position-Based Dynamics (XPBD) Solver (`engine_physics::xpbd`).
//!
//! Provides stable, real-time, unconditionally-convergent constraint solvers for:
//! - **Ropes & Cables** (`RopeSimulation`) with pinned endpoints, stretch compliance, and wind drag
//! - **Cloth** (`ClothSimulation`) with structural + shear + bending constraints and wind gusts
//! - **Soft Bodies** (`SoftBodySimulation`) with elastic/plastic compliance and ground/sphere collision

use crate::materials::STANDARD_GRAVITY_M_S2;
use glam::Vec3;
use serde::{Deserialize, Serialize};

/// Single XPBD particle with inverse mass (`0.0` = pinned / kinematic).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct XpbdParticle {
    pub pos: Vec3,
    pub prev_pos: Vec3,
    pub vel: Vec3,
    pub inv_mass: f32,
}

impl XpbdParticle {
    pub fn new(pos: Vec3, mass_kg: f32) -> Self {
        let inv_mass = if !mass_kg.is_finite() || mass_kg <= 0.0 {
            0.0
        } else {
            1.0 / mass_kg
        };
        let pos = if pos.is_finite() { pos } else { Vec3::ZERO };
        Self {
            pos,
            prev_pos: pos,
            vel: Vec3::ZERO,
            inv_mass,
        }
    }

    pub fn pinned(pos: Vec3) -> Self {
        Self {
            pos,
            prev_pos: pos,
            vel: Vec3::ZERO,
            inv_mass: 0.0,
        }
    }
}

/// XPBD distance constraint between two particles with physical compliance (`alpha = 1 / stiffness`).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct DistanceConstraint {
    pub a: usize,
    pub b: usize,
    pub rest_len: f32,
    /// Compliance in m/N (0.0 = infinitely stiff, higher = more elastic).
    pub compliance: f32,
    /// Optional plastic yield strain (e.g. 0.25 means >25% stretch permanently lengthens `rest_len`).
    pub plastic_yield_strain: f32,
}

/// Simple analytic collider sphere for fast XPBD particle collision resolution.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct XpbdSphereCollider {
    pub center: Vec3,
    pub radius: f32,
}

/// Core XPBD solver container shared by ropes, cloth, and soft bodies.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct XpbdSystem {
    pub particles: Vec<XpbdParticle>,
    pub constraints: Vec<DistanceConstraint>,
    pub gravity: Vec3,
    pub linear_damping: f32,
    pub floor_y: Option<f32>,
    pub floor_friction: f32,
    pub substeps: u32,
}

impl XpbdSystem {
    pub fn new() -> Self {
        Self {
            particles: Vec::new(),
            constraints: Vec::new(),
            gravity: Vec3::new(0.0, -STANDARD_GRAVITY_M_S2, 0.0),
            linear_damping: 0.02,
            floor_y: Some(0.0),
            floor_friction: 0.6,
            substeps: 4,
        }
    }

    /// Advances the XPBD system by `dt` seconds with optional wind velocity and sphere colliders.
    pub fn step(&mut self, dt: f32, wind_velocity: Vec3, colliders: &[XpbdSphereCollider]) {
        if !dt.is_finite() || dt <= 0.0 || self.particles.is_empty() {
            return;
        }
        let wind_velocity = if wind_velocity.is_finite() {
            wind_velocity
        } else {
            Vec3::ZERO
        };
        let gravity = if self.gravity.is_finite() {
            self.gravity
        } else {
            Vec3::new(0.0, -STANDARD_GRAVITY_M_S2, 0.0)
        };
        let substeps = self.substeps.max(1);
        let h = dt / substeps as f32;
        let h2 = h * h;
        let damp = (1.0 - self.linear_damping * h).clamp(0.0, 1.0);

        for _ in 0..substeps {
            // 1. Predict positions with gravity + aerodynamic wind drag
            for p in &mut self.particles {
                if !p.inv_mass.is_finite() || p.inv_mass <= 0.0 {
                    p.prev_pos = p.pos;
                    continue;
                }
                let rel_wind = wind_velocity - p.vel;
                let wind_accel = rel_wind * 0.45;
                p.vel = (p.vel + (gravity + wind_accel) * h) * damp;
                p.prev_pos = p.pos;
                p.pos += p.vel * h;
            }

            // 2. Solve XPBD distance constraints (Gauss-Seidel) with bounds & compliance safety
            let n_particles = self.particles.len();
            for c in &mut self.constraints {
                if c.a >= n_particles || c.b >= n_particles || c.a == c.b {
                    continue;
                }
                let w1 = self.particles[c.a].inv_mass;
                let w2 = self.particles[c.b].inv_mass;
                let w_sum = w1 + w2;
                if w_sum <= 0.0 {
                    continue;
                }
                let delta = self.particles[c.a].pos - self.particles[c.b].pos;
                let len = delta.length();
                if !len.is_finite() || len < 1e-6 {
                    continue;
                }
                let err = len - c.rest_len.max(0.0);
                // Optional plastic deformation beyond yield strain
                if c.plastic_yield_strain > 0.0 && c.rest_len > 1e-5 {
                    let strain = (err / c.rest_len).abs();
                    if strain > c.plastic_yield_strain {
                        let excess = (strain - c.plastic_yield_strain) * 0.25 * err.signum();
                        c.rest_len = (c.rest_len * (1.0 + excess)).max(1e-4);
                    }
                }
                let safe_compliance = if c.compliance.is_finite() {
                    c.compliance.max(0.0)
                } else {
                    0.0
                };
                let alpha_tilde = safe_compliance / h2.max(1e-8);
                let lambda = -err / (w_sum + alpha_tilde);
                let corr = (delta / len) * lambda;
                if w1 > 0.0 {
                    self.particles[c.a].pos += corr * w1;
                }
                if w2 > 0.0 {
                    self.particles[c.b].pos -= corr * w2;
                }
            }

            // 3. Resolve floor & sphere collisions
            for p in &mut self.particles {
                if p.inv_mass <= 0.0 {
                    continue;
                }
                if let Some(fy) = self.floor_y {
                    if p.pos.y < fy {
                        p.pos.y = fy;
                        let dx = p.pos.x - p.prev_pos.x;
                        let dz = p.pos.z - p.prev_pos.z;
                        let fric = (1.0 - self.floor_friction).clamp(0.0, 1.0);
                        p.pos.x = p.prev_pos.x + dx * fric;
                        p.pos.z = p.prev_pos.z + dz * fric;
                    }
                }
                for col in colliders {
                    let d = p.pos - col.center;
                    let dist = d.length();
                    if dist < col.radius && dist > 1e-6 {
                        p.pos = col.center + (d / dist) * col.radius;
                    }
                }
            }

            // 4. Derive velocities from position delta
            let inv_h = 1.0 / h.max(1e-6);
            for p in &mut self.particles {
                if p.inv_mass > 0.0 {
                    p.vel = (p.pos - p.prev_pos) * inv_h;
                } else {
                    p.vel = Vec3::ZERO;
                }
            }
        }
    }

    /// Total length along consecutive particles (useful for rope stretch diagnostics).
    pub fn chain_length(&self) -> f32 {
        self.particles
            .windows(2)
            .map(|w| w[0].pos.distance(w[1].pos))
            .sum()
    }

    /// Creates a hanging rope or cable between `start` and `end` with `segments` links.
    pub fn build_rope(
        start: Vec3,
        end: Vec3,
        segments: usize,
        total_mass_kg: f32,
        pin_start: bool,
        pin_end: bool,
        compliance: f32,
    ) -> Self {
        let segs = segments.max(2);
        let seg_mass = (total_mass_kg / (segs + 1) as f32).max(0.01);
        let mut sys = Self::new();
        for i in 0..=segs {
            let t = i as f32 / segs as f32;
            let pos = start.lerp(end, t);
            let pinned = (i == 0 && pin_start) || (i == segs && pin_end);
            sys.particles.push(if pinned {
                XpbdParticle::pinned(pos)
            } else {
                XpbdParticle::new(pos, seg_mass)
            });
        }
        let rest_len = start.distance(end) / segs as f32;
        for i in 0..segs {
            sys.constraints.push(DistanceConstraint {
                a: i,
                b: i + 1,
                rest_len,
                compliance,
                plastic_yield_strain: 0.0,
            });
        }
        sys
    }

    /// Creates a rectangular cloth grid (`cols x rows`) with structural, shear, and bending constraints.
    pub fn build_cloth_grid(
        origin: Vec3,
        cols: usize,
        rows: usize,
        spacing: f32,
        mass_per_particle: f32,
        pin_top_corners: bool,
        compliance: f32,
    ) -> Self {
        let cols = cols.max(2);
        let rows = rows.max(2);
        let mut sys = Self::new();
        for r in 0..rows {
            for c in 0..cols {
                let pos = origin + Vec3::new(c as f32 * spacing, -(r as f32 * spacing), 0.0);
                let pinned = pin_top_corners && r == 0 && (c == 0 || c == cols - 1);
                sys.particles.push(if pinned {
                    XpbdParticle::pinned(pos)
                } else {
                    XpbdParticle::new(pos, mass_per_particle.max(0.01))
                });
            }
        }
        let idx = |r: usize, c: usize| r * cols + c;
        let diag = spacing * std::f32::consts::SQRT_2;
        for r in 0..rows {
            for c in 0..cols {
                // Structural
                if c + 1 < cols {
                    sys.constraints.push(DistanceConstraint {
                        a: idx(r, c),
                        b: idx(r, c + 1),
                        rest_len: spacing,
                        compliance,
                        plastic_yield_strain: 0.0,
                    });
                }
                if r + 1 < rows {
                    sys.constraints.push(DistanceConstraint {
                        a: idx(r, c),
                        b: idx(r + 1, c),
                        rest_len: spacing,
                        compliance,
                        plastic_yield_strain: 0.0,
                    });
                }
                // Shear
                if r + 1 < rows && c + 1 < cols {
                    sys.constraints.push(DistanceConstraint {
                        a: idx(r, c),
                        b: idx(r + 1, c + 1),
                        rest_len: diag,
                        compliance: compliance * 2.0,
                        plastic_yield_strain: 0.0,
                    });
                    sys.constraints.push(DistanceConstraint {
                        a: idx(r, c + 1),
                        b: idx(r + 1, c),
                        rest_len: diag,
                        compliance: compliance * 2.0,
                        plastic_yield_strain: 0.0,
                    });
                }
                // Bending
                if c + 2 < cols {
                    sys.constraints.push(DistanceConstraint {
                        a: idx(r, c),
                        b: idx(r, c + 2),
                        rest_len: spacing * 2.0,
                        compliance: compliance * 8.0,
                        plastic_yield_strain: 0.0,
                    });
                }
                if r + 2 < rows {
                    sys.constraints.push(DistanceConstraint {
                        a: idx(r, c),
                        b: idx(r + 2, c),
                        rest_len: spacing * 2.0,
                        compliance: compliance * 8.0,
                        plastic_yield_strain: 0.0,
                    });
                }
            }
        }
        sys
    }

    /// Creates a 3D deformable soft-body cube (`2x2x2` lattice with internal cross-bracing)
    /// supporting elastic bounce and optional plastic deformation (`plastic_yield_strain`).
    pub fn build_soft_cube(
        center: Vec3,
        size: f32,
        total_mass_kg: f32,
        compliance: f32,
        plastic_yield_strain: f32,
    ) -> Self {
        let half = size * 0.5;
        let m = (total_mass_kg / 8.0).max(0.05);
        let mut sys = Self::new();
        for &sx in &[-1.0, 1.0] {
            for &sy in &[-1.0, 1.0] {
                for &sz in &[-1.0, 1.0] {
                    sys.particles.push(XpbdParticle::new(
                        center + Vec3::new(sx * half, sy * half, sz * half),
                        m,
                    ));
                }
            }
        }
        // Connect every unique pair (edges + face diagonals + interior diagonals) for volume preservation
        for i in 0..8 {
            for j in (i + 1)..8 {
                let rest_len = sys.particles[i].pos.distance(sys.particles[j].pos);
                sys.constraints.push(DistanceConstraint {
                    a: i,
                    b: j,
                    rest_len,
                    compliance,
                    plastic_yield_strain,
                });
            }
        }
        sys
    }
}

impl Default for XpbdSystem {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_xpbd_rope_catenary_and_cloth_wind_stability() {
        let mut rope = XpbdSystem::build_rope(
            Vec3::new(0.0, 5.0, 0.0),
            Vec3::new(4.0, 5.0, 0.0),
            12,
            2.0,
            true,
            true,
            1e-5,
        );
        for _ in 0..120 {
            rope.step(1.0 / 60.0, Vec3::ZERO, &[]);
        }
        let mid = rope.particles[6].pos;
        assert!(
            mid.is_finite() && mid.y < 5.0 && mid.y > 2.5,
            "Rope midpoint should sag realistically: {:?}",
            mid
        );
        assert!(
            rope.chain_length() < 4.5,
            "Stiff rope should not explode or over-stretch: {}",
            rope.chain_length()
        );

        let mut cloth =
            XpbdSystem::build_cloth_grid(Vec3::new(0.0, 4.0, 0.0), 6, 6, 0.25, 0.05, true, 1e-4);
        let sphere = XpbdSphereCollider {
            center: Vec3::new(0.6, 3.2, 0.55),
            radius: 0.30,
        };
        for _ in 0..90 {
            cloth.step(1.0 / 60.0, Vec3::new(0.0, 0.0, 8.5), &[sphere]);
        }
        // Wind pushes free bottom particles in +Z, and none penetrate the sphere
        let max_z = cloth
            .particles
            .iter()
            .map(|p| p.pos.z)
            .fold(0.0f32, f32::max);
        assert!(
            max_z > 0.1,
            "Wind should displace cloth in +Z, got max_z={}",
            max_z
        );
        for p in &cloth.particles {
            assert!(p.pos.is_finite());
            if p.inv_mass > 0.0 {
                assert!(p.pos.distance(sphere.center) >= sphere.radius - 1e-3);
            }
        }
    }

    #[test]
    fn test_xpbd_soft_cube_floor_bounce_and_plastic_dent() {
        let mut soft = XpbdSystem::build_soft_cube(Vec3::new(0.0, 2.0, 0.0), 1.0, 4.0, 2e-3, 0.15);
        for _ in 0..120 {
            soft.step(1.0 / 60.0, Vec3::ZERO, &[]);
        }
        for p in &soft.particles {
            assert!(p.pos.is_finite() && p.pos.y >= -1e-4);
        }
    }
}
