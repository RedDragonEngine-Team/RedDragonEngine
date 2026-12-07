//! Real-Time Dynamic Global Illumination (GI) & 6-Axis Ambient Cube Probe System.
//!
//! Designed for both high-end visuals (Lumen-style multi-directional color bleeding,
//! specular IBL, soft shadow bounce) AND low-end hardware (zero RT hardware required,
//! amortized probe updates, 4 scalability tiers: Low/iGPU, Medium, High, Ultra).

use engine_core::EngineContext;
use glam::Vec3;
use serde::{Deserialize, Serialize};

/// Scalability presets balancing visual richness and performance across low-end to high-end GPUs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[repr(u32)]
pub enum GiQuality {
    /// Low-End / iGPU: 1-tap shadows, amortized probe updates (every 4 frames), fast 6-axis ambient cube.
    Low = 0,
    /// Balanced: 4-tap PCF shadows, directional color bleeding, cavity AO, updates every 2 frames.
    Medium = 1,
    /// Lumen-Like: 9-tap soft PCF shadows, multi-bounce color bleeding, 6-axis specular IBL & atmospheric haze.
    #[default]
    High = 2,
    /// Cinematic: Per-frame dynamic probe updates, rich 2-bounce color bleeding, full specular IBL & sun haze.
    Ultra = 3,
}

impl GiQuality {
    pub const ALL: [GiQuality; 4] = [
        GiQuality::Low,
        GiQuality::Medium,
        GiQuality::High,
        GiQuality::Ultra,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "Low (iGPU)",
            Self::Medium => "Medium",
            Self::High => "High (Lumen)",
            Self::Ultra => "Ultra",
        }
    }

    /// How many frames between full probe re-evaluations (amortizes CPU cost on low-end hardware).
    pub fn update_interval_frames(self) -> u32 {
        match self {
            Self::Low => 4,
            Self::Medium => 2,
            Self::High | Self::Ultra => 1,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PointLight {
    pub position: Vec3,
    pub color: [f32; 3],
    pub intensity: f32,
    pub radius: f32,
}

/// 6-Axis Directional Irradiance Cube (`+X, -X, +Y, -Y, +Z, -Z`) — ultra-fast GPU evaluation!
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct GiAmbientCube {
    pub pos_x: Vec3,
    pub neg_x: Vec3,
    pub pos_y: Vec3,
    pub neg_y: Vec3,
    pub pos_z: Vec3,
    pub neg_z: Vec3,
}

impl Default for GiAmbientCube {
    fn default() -> Self {
        Self {
            pos_x: Vec3::splat(0.22),
            neg_x: Vec3::splat(0.22),
            pos_y: Vec3::new(0.32, 0.48, 0.72),
            neg_y: Vec3::new(0.20, 0.16, 0.12),
            pos_z: Vec3::splat(0.22),
            neg_z: Vec3::splat(0.22),
        }
    }
}

impl GiAmbientCube {
    pub fn lerp(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        Self {
            pos_x: self.pos_x.lerp(other.pos_x, t),
            neg_x: self.neg_x.lerp(other.neg_x, t),
            pos_y: self.pos_y.lerp(other.pos_y, t),
            neg_y: self.neg_y.lerp(other.neg_y, t),
            pos_z: self.pos_z.lerp(other.pos_z, t),
            neg_z: self.neg_z.lerp(other.neg_z, t),
        }
    }

    /// Injects directional light from direction `dir` (pointing FROM probe TOWARD light/surface).
    pub fn add_directional(&mut self, dir: Vec3, color: Vec3) {
        let d = dir.normalize_or_zero();
        if d.x > 0.0 { self.pos_x += color * d.x; } else { self.neg_x += color * (-d.x); }
        if d.y > 0.0 { self.pos_y += color * d.y; } else { self.neg_y += color * (-d.y); }
        if d.z > 0.0 { self.pos_z += color * d.z; } else { self.neg_z += color * (-d.z); }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GiProbe {
    pub position: Vec3,
    pub cube: GiAmbientCube,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DynamicGiSystem {
    pub point_lights: Vec<PointLight>,
    pub probes: Vec<GiProbe>,
    pub bounce_albedo: Vec3,
    #[serde(skip)]
    frame_counter: u32,
    #[serde(skip)]
    cached_cube: GiAmbientCube,
}

impl DynamicGiSystem {
    pub fn new() -> Self {
        Self {
            point_lights: vec![PointLight {
                position: Vec3::new(3.0, 3.5, 2.0),
                color: [1.0, 0.72, 0.42],
                intensity: 3.0,
                radius: 14.0,
            }],
            probes: Vec::new(),
            bounce_albedo: Vec3::new(0.42, 0.34, 0.26),
            frame_counter: 0,
            cached_cube: GiAmbientCube::default(),
        }
    }

    /// Recomputes dynamic 6-axis irradiance probes with real scene surface color bleeding & point lights.
    /// Amortized automatically according to `quality` for low-end hardware performance!
    #[allow(clippy::too_many_arguments)]
    pub fn update_probes_with_world(
        &mut self,
        ctx: &EngineContext,
        focus_pos: Vec3,
        sun_dir: Vec3,
        sun_color: Vec3,
        sky_color: Vec3,
        ground_color: Vec3,
        bounce_strength: f32,
        quality: GiQuality,
    ) {
        self.frame_counter = self.frame_counter.wrapping_add(1);
        let interval = quality.update_interval_frames();
        if !self.probes.is_empty() && !self.frame_counter.is_multiple_of(interval) {
            return;
        }

        if self.probes.is_empty() {
            for x in -1..=1 {
                for z in -1..=1 {
                    self.probes.push(GiProbe {
                        position: Vec3::new(x as f32 * 8.0, 2.5, z as f32 * 8.0),
                        cube: GiAmbientCube::default(),
                    });
                }
            }
        }

        let sun_n = sun_dir.normalize_or_zero();
        let sun_dot = sun_n.y.max(0.05);

        // Gather a compact budget of nearby colored/emissive surfaces for real-time Color Bleeding!
        let max_bounce_samples = match quality {
            GiQuality::Low => 0,
            GiQuality::Medium => 12,
            GiQuality::High => 28,
            GiQuality::Ultra => 48,
        };
        let mut bounce_emitters: Vec<(Vec3, Vec3)> = Vec::new();
        if max_bounce_samples > 0 {
            let world = ctx.world.read();
            let mats = ctx.materials.read();
            for ent in world.entities.values().take(max_bounce_samples * 2) {
                if !ent.active || ent.mesh.is_none() {
                    continue;
                }
                let mat = ent
                    .material
                    .as_deref()
                    .and_then(|n| mats.get(n))
                    .or_else(|| mats.get("default"));
                if let Some(m) = mat {
                    let pos = ent.transform.position;
                    if pos.distance_squared(focus_pos) > 36.0 * 36.0 {
                        continue;
                    }
                    // Emissive surfaces + sunlit colored albedos contribute indirect bounce!
                    let albedo = Vec3::new(m.base_color[0], m.base_color[1], m.base_color[2]);
                    let emissive = Vec3::from_array(m.emissive) * m.emissive_strength;
                    let bounce_col = (albedo * sun_color * (0.28 * sun_dot) + emissive * 0.65) * bounce_strength;
                    if bounce_col.length_squared() > 0.002 {
                        bounce_emitters.push((pos, bounce_col));
                        if bounce_emitters.len() >= max_bounce_samples {
                            break;
                        }
                    }
                }
            }
        }

        // Horizon color = warm sunlit mix of sky and ground
        let horizon = sky_color.lerp(ground_color, 0.45) + sun_color * (0.14 * sun_dot);
        let warm_sun_bounce = sun_color * self.bounce_albedo * (0.55 * sun_dot * bounce_strength);

        for p in &mut self.probes {
            let mut target = GiAmbientCube {
                pos_x: horizon,
                neg_x: horizon,
                pos_y: sky_color * (0.45 + 0.55 * sun_dot),
                neg_y: ground_color + warm_sun_bounce,
                pos_z: horizon,
                neg_z: horizon,
            };

            // Sun atmospheric indirect scattering along sun horizontal direction
            target.add_directional(sun_n, sun_color * (0.32 * sun_dot));
            // Opposite-side warm bounce (e.g. sunlit wall bouncing light back across the courtyard!)
            target.add_directional(-sun_n, warm_sun_bounce * 0.85);

            // Inject dynamic Point Lights directionally into the 6-axis cube!
            for l in &self.point_lights {
                let to_l = l.position - p.position;
                let d = to_l.length().max(0.5);
                if d < l.radius * 1.4 {
                    let att = (1.0 - d / (l.radius * 1.4)).clamp(0.0, 1.0).powi(2) * l.intensity * 0.34;
                    let col = Vec3::from_array(l.color) * att;
                    target.add_directional(to_l / d, col);
                    // Subtle secondary omni-bounce from nearby walls
                    target.neg_y += col * 0.28;
                }
            }

            // Inject real scene surface Color Bleeding (red/gold banners, glowing props, warm stone!)
            for (bpos, bcol) in &bounce_emitters {
                let to_b = *bpos - p.position;
                let d2 = to_b.length_squared().max(2.0);
                if d2 < 24.0 * 24.0 {
                    let w = (1.0 / (1.0 + d2 * 0.08)) * 0.18;
                    target.add_directional(to_b, *bcol * w);
                }
            }

            // Smooth temporal blend (prevents any popping when moving lights or changing sun angle)
            p.cube = p.cube.lerp(target, 0.35);
        }

        self.cached_cube = self.sample_cube(focus_pos);
    }

    /// Sample blended 6-axis dynamic GI ambient cube at a world position.
    pub fn sample_cube(&self, pos: Vec3) -> GiAmbientCube {
        if self.probes.is_empty() {
            return self.cached_cube;
        }
        let mut w_sum = 0.0;
        let mut acc = GiAmbientCube {
            pos_x: Vec3::ZERO,
            neg_x: Vec3::ZERO,
            pos_y: Vec3::ZERO,
            neg_y: Vec3::ZERO,
            pos_z: Vec3::ZERO,
            neg_z: Vec3::ZERO,
        };
        for p in &self.probes {
            let w = 1.0 / (p.position.distance_squared(pos) + 1.5);
            w_sum += w;
            acc.pos_x += p.cube.pos_x * w;
            acc.neg_x += p.cube.neg_x * w;
            acc.pos_y += p.cube.pos_y * w;
            acc.neg_y += p.cube.neg_y * w;
            acc.pos_z += p.cube.pos_z * w;
            acc.neg_z += p.cube.neg_z * w;
        }
        let inv = 1.0 / w_sum.max(1e-5);
        GiAmbientCube {
            pos_x: acc.pos_x * inv,
            neg_x: acc.neg_x * inv,
            pos_y: acc.pos_y * inv,
            neg_y: acc.neg_y * inv,
            pos_z: acc.pos_z * inv,
            neg_z: acc.neg_z * inv,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_six_axis_dynamic_gi_color_bleeding_and_scalability() {
        let ctx = EngineContext::new();
        let mut gi = DynamicGiSystem::new();
        gi.point_lights.push(PointLight {
            position: Vec3::new(4.0, 2.0, 0.0),
            color: [1.0, 0.2, 0.1],
            intensity: 6.0,
            radius: 12.0,
        });
        for _ in 0..6 {
            gi.update_probes_with_world(
                &ctx,
                Vec3::ZERO,
                Vec3::new(0.4, 0.9, 0.2).normalize(),
                Vec3::new(1.0, 0.95, 0.85),
                Vec3::new(0.3, 0.5, 0.85),
                Vec3::new(0.2, 0.16, 0.12),
                1.0,
                GiQuality::High,
            );
        }
        let cube = gi.sample_cube(Vec3::ZERO);
        assert!(cube.pos_x.x > cube.neg_x.x, "Red point light at +X should bleed warmer light into +X axis");
        assert!(cube.pos_y.z > cube.neg_y.z, "Blue sky should dominate +Y axis");
        assert_eq!(GiQuality::Low.update_interval_frames(), 4);
    }
}
