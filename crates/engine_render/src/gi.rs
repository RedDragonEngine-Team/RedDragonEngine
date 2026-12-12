//! Real-Time Dynamic Global Illumination (GI) & 6-Axis Ambient Cube Probe System.
//!
//! Multi-directional color bleeding, specular IBL and amortized probe updates.

use engine_core::material::MaterialBlendMode;
use engine_core::mesh::Aabb;
pub use engine_core::settings::GiQuality;
use engine_core::EngineContext;
use glam::{Mat4, Vec3};
use serde::{Deserialize, Serialize};

fn linear_rgb(rgb: Vec3) -> Vec3 {
    Vec3::from_array(
        rgb.to_array()
            .map(crate::physical_lighting::srgb_to_linear_f32),
    )
}

// Double sided, with an unnormalised local direction so t stays in world metres.
fn probe_triangle(o: Vec3, d: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Option<f32> {
    let e = b - a;
    let f = c - a;
    let p = d.cross(f);
    let det = e.dot(p);
    if det.abs() <= 1e-7 * e.length() * p.length() {
        return None;
    }
    let s = o - a;
    let u = s.dot(p) / det;
    let q = s.cross(e);
    let v = d.dot(q) / det;
    let t = f.dot(q) / det;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && t > 0.05).then_some(t)
}

fn world_bounds(bounds: Aabb, model: Mat4) -> (Vec3, Vec3) {
    let extent = bounds.extents();
    let half_ext = model.x_axis.truncate().abs() * extent.x
        + model.y_axis.truncate().abs() * extent.y
        + model.z_axis.truncate().abs() * extent.z;
    (model.transform_point3(bounds.center()), half_ext)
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
        let neutral = linear_rgb(Vec3::splat(0.22));
        Self {
            pos_x: neutral,
            neg_x: neutral,
            pos_y: linear_rgb(Vec3::new(0.32, 0.48, 0.72)),
            neg_y: linear_rgb(Vec3::new(0.20, 0.16, 0.12)),
            pos_z: neutral,
            neg_z: neutral,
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
        if d.x > 0.0 {
            self.pos_x += color * d.x;
        } else {
            self.neg_x += color * (-d.x);
        }
        if d.y > 0.0 {
            self.pos_y += color * d.y;
        } else {
            self.neg_y += color * (-d.y);
        }
        if d.z > 0.0 {
            self.pos_z += color * d.z;
        } else {
            self.neg_z += color * (-d.z);
        }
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
    #[serde(skip)]
    grid_anchor: Option<(u64, Vec3)>,
    #[serde(skip)]
    mesh_aabb_cache: std::collections::HashMap<String, Aabb>,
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
            grid_anchor: None,
            mesh_aabb_cache: std::collections::HashMap::new(),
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
        sun_intensity: f32,
        sky_color: Vec3,
        ground_color: Vec3,
        bounce_strength: f32,
        quality: GiQuality,
    ) {
        self.frame_counter = self.frame_counter.wrapping_add(1);
        let anchor = (focus_pos / 8.0).round() * 8.0 + Vec3::Y * 2.5;
        let world_id = ctx.world.read().instance_id();
        if self.grid_anchor != Some((world_id, anchor)) {
            self.probes.clear();
            self.grid_anchor = Some((world_id, anchor));
        }
        let interval = quality.update_interval_frames();
        if !self.probes.is_empty() && !self.frame_counter.is_multiple_of(interval) {
            return;
        }

        if self.probes.is_empty() {
            for x in -1..=1 {
                for z in -1..=1 {
                    self.probes.push(GiProbe {
                        position: anchor + Vec3::new(x as f32 * 8.0, 0.0, z as f32 * 8.0),
                        cube: GiAmbientCube::default(),
                    });
                }
            }
        }

        let sun_n = sun_dir.normalize_or_zero();
        let sun_height = sun_n.y.max(0.0);
        let sun_gain = sun_height * sun_intensity.max(0.0);
        let sun_incident = linear_rgb(sun_color) * sun_gain;
        let sky_color = linear_rgb(sky_color);
        let ground_color = linear_rgb(ground_color);
        let bounce_strength = bounce_strength.clamp(0.0, 2.5);

        // Collect real scene AABBs (position, half_extents, albedo, emissive) for ray-AABB occlusion & color bleeding!
        let max_bounce_samples = match quality {
            GiQuality::Low => 12,
            GiQuality::Medium => 28,
            GiQuality::High => 48,
            GiQuality::Ultra => 96,
        };
        let mut occluders = Vec::new();
        let mut geometry = std::collections::HashMap::new();
        {
            let world = ctx.world.read();
            let mats = ctx.materials.read();
            let registry = ctx.asset_registry.read();
            for ent in world.entities.values() {
                if !ent.active {
                    continue;
                }
                let Some(mesh_name) = ent.mesh.as_deref() else {
                    continue;
                };
                let mat = ent
                    .material
                    .as_deref()
                    .and_then(|n| mats.get(n))
                    .or_else(|| mats.get("default"));
                if let Some(m) = mat {
                    if m.blend_mode != MaterialBlendMode::Opaque || m.pbr_ext.transmission > 0.05 {
                        continue;
                    }
                    let Some(mesh) = registry.peek_mesh_by_name(mesh_name) else {
                        continue;
                    };
                    if mesh.vertices.is_empty() {
                        continue;
                    }
                    let local_aabb = if let Some(&cached) = self.mesh_aabb_cache.get(mesh_name) {
                        cached
                    } else {
                        let computed = mesh.aabb();
                        self.mesh_aabb_cache.insert(mesh_name.to_string(), computed);
                        computed
                    };
                    let (center, extent) = world_bounds(local_aabb, world.world_matrix(ent.id));
                    if !center.is_finite() || !extent.is_finite() {
                        continue;
                    }
                    let nearest = focus_pos.clamp(center - extent, center + extent);
                    let distance = nearest.distance_squared(focus_pos);
                    if distance > 42.0 * 42.0 {
                        continue;
                    }
                    let decode = |rgb| {
                        if m.linear_color_factors {
                            rgb
                        } else {
                            linear_rgb(rgb)
                        }
                    };
                    let albedo =
                        decode(Vec3::new(m.base_color[0], m.base_color[1], m.base_color[2]));
                    let emissive = decode(Vec3::from_array(m.emissive)) * m.emissive_strength;
                    if matches!(quality, GiQuality::High | GiQuality::Ultra)
                        && mesh.skin_weights.is_empty()
                        && !mesh.indices.is_empty()
                        && mesh.indices.len()
                            <= if quality == GiQuality::Ultra {
                                12288
                            } else {
                                768
                            }
                    {
                        let inverse = world.world_matrix(ent.id).inverse();
                        if inverse.is_finite() {
                            geometry.insert(ent.id, (inverse, mesh));
                        }
                    }
                    occluders.push((distance, ent.id, center, extent, albedo, emissive));
                }
            }
        }
        let compare =
            |a: &(f32, engine_core::world::EntityId, Vec3, Vec3, Vec3, Vec3),
             b: &(f32, engine_core::world::EntityId, Vec3, Vec3, Vec3, Vec3)| {
                a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))
            };
        if occluders.len() > max_bounce_samples {
            occluders.select_nth_unstable_by(max_bounce_samples, compare);
            occluders.truncate(max_bounce_samples);
        }
        occluders.sort_unstable_by(compare);

        // Keep mesh references aligned with the sorted broad phase, outside the ray loop.
        let surfaces: Vec<_> = occluders.iter().map(|item| geometry.get(&item.1)).collect();
        let trace_axis = |origin: Vec3, dir: Vec3, max_t: f32| -> Option<(f32, Vec3, Vec3)> {
            let inv = Vec3::new(
                if dir.x.abs() > 1e-5 { 1.0 / dir.x } else { 1e9 },
                if dir.y.abs() > 1e-5 { 1.0 / dir.y } else { 1e9 },
                if dir.z.abs() > 1e-5 { 1.0 / dir.z } else { 1e9 },
            );
            let mut best_t = max_t;
            let mut hit_data = None;
            for (&(_, _, c, he, alb, em), surface) in occluders.iter().zip(&surfaces) {
                let bmin = c - he;
                let bmax = c + he;
                let t1 = (bmin - origin) * inv;
                let t2 = (bmax - origin) * inv;
                let tmin = t1.min(t2).max_element();
                let tmax = t1.max(t2).min_element();
                if tmax < tmin.max(0.05) || tmin >= best_t {
                    continue;
                }
                if let Some((inverse, mesh)) = surface {
                    let o = inverse.transform_point3(origin);
                    let d = inverse.transform_vector3(dir);
                    let vertex = |i: u32| {
                        mesh.vertices
                            .get(i as usize)
                            .map(|v| Vec3::from_array(v.position))
                    };
                    for tri in mesh.indices.chunks_exact(3) {
                        let (Some(a), Some(b), Some(c)) =
                            (vertex(tri[0]), vertex(tri[1]), vertex(tri[2]))
                        else {
                            continue;
                        };
                        if let Some(t) = probe_triangle(o, d, a, b, c).filter(|&t| t < best_t) {
                            best_t = t;
                            hit_data = Some((t, alb, em));
                        }
                    }
                } else if tmin > 0.05 {
                    best_t = tmin;
                    hit_data = Some((tmin, alb, em));
                }
            }
            hit_data
        };

        let horizon = sky_color.lerp(ground_color, 0.45);
        let warm_sun_bounce = sun_incident * self.bounce_albedo * (0.48 * bounce_strength);

        for p in &mut self.probes {
            let sky_open = trace_axis(p.position, Vec3::Y, 16.0).is_none();
            let sun_open = sun_gain > 0.0 && trace_axis(p.position, sun_n, 24.0).is_none();
            let sky_mult = if sky_open { 1.0 } else { 0.12 };
            let incident = sky_color * (0.18 * sky_mult)
                + if sun_open {
                    sun_incident * 0.35
                } else {
                    Vec3::ZERO
                };
            let eval_dir = |dir: Vec3, miss_col: Vec3| -> Vec3 {
                if let Some((dist, alb, em)) = trace_axis(p.position, dir, 18.0) {
                    let att = 1.0 / (1.0 + dist * dist * 0.09);
                    let lit_surf = alb * incident * bounce_strength + em * 0.75;
                    lit_surf * att
                } else {
                    miss_col
                }
            };
            let mut target = GiAmbientCube {
                pos_x: eval_dir(Vec3::X, horizon * sky_mult),
                neg_x: eval_dir(Vec3::NEG_X, horizon * sky_mult),
                pos_y: eval_dir(Vec3::Y, sky_color * (0.45 + 0.55 * sun_height)),
                neg_y: eval_dir(Vec3::NEG_Y, ground_color),
                pos_z: eval_dir(Vec3::Z, horizon * sky_mult),
                neg_z: eval_dir(Vec3::NEG_Z, horizon * sky_mult),
            };

            if sun_open {
                // The direct sun is shaded separately. Only its ground bounce goes into GI.
                target.add_directional(-sun_n, warm_sun_bounce * 0.65);
            }

            // Inject dynamic Point Lights directionally ONLY when unobstructed by scene AABBs!
            for l in &self.point_lights {
                let to_l = l.position - p.position;
                let d = to_l.length().max(0.5);
                if d < l.radius * 1.4 {
                    let dir = to_l / d;
                    let occluded = trace_axis(p.position, dir, d - 0.15).is_some();
                    let vis = if occluded { 0.12 } else { 1.0 };
                    let att = (1.0 - d / (l.radius * 1.4)).clamp(0.0, 1.0).powi(2)
                        * l.intensity
                        * 0.30
                        * vis;
                    let col = linear_rgb(Vec3::from_array(l.color)) * att;
                    target.add_directional(dir, col);
                }
            }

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
    #[test]
    fn probe_triangle_rejects_empty_bounds_and_preserves_world_distance() {
        let cast = |x, y| {
            super::probe_triangle(
                Vec3::new(x, y, 1.),
                -Vec3::Z * 0.25,
                Vec3::ZERO,
                Vec3::X,
                Vec3::Y,
            )
        };
        assert_eq!(cast(0.8, 0.8), None);
        assert_eq!(cast(0.2, 0.2), Some(4.));
    }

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
                1.0,
                Vec3::new(0.3, 0.5, 0.85),
                Vec3::new(0.2, 0.16, 0.12),
                1.0,
                GiQuality::High,
            );
        }
        let cube = gi.sample_cube(Vec3::ZERO);
        assert!(
            cube.pos_x.x > cube.neg_x.x,
            "Red point light at +X should bleed warmer light into +X axis"
        );
        assert!(
            cube.pos_y.z > cube.neg_y.z,
            "Blue sky should dominate +Y axis"
        );
        assert_eq!(GiQuality::Low.update_interval_frames(), 4);
    }

    #[test]
    fn solar_bounce_follows_light_intensity_without_affecting_sky_fill() {
        let ctx = EngineContext::new();
        let sample = |sun_intensity, bounce_strength| {
            let mut gi = DynamicGiSystem::new();
            gi.point_lights.clear();
            for _ in 0..24 {
                gi.update_probes_with_world(
                    &ctx,
                    Vec3::ZERO,
                    Vec3::Y,
                    Vec3::ONE,
                    sun_intensity,
                    Vec3::new(0.3, 0.5, 0.85),
                    Vec3::new(0.2, 0.16, 0.12),
                    bounce_strength,
                    GiQuality::High,
                );
            }
            gi.sample_cube(Vec3::ZERO)
        };
        let sun_off = sample(0.0, 1.0);
        let bounce_off = sample(1.0, 0.0);
        let bounce_on = sample(1.0, 1.0);
        let bounce_twice = sample(1.0, 2.0);

        assert!(sun_off.pos_y.abs_diff_eq(bounce_on.pos_y, 1e-5));
        assert!(sun_off.neg_y.abs_diff_eq(bounce_off.neg_y, 1e-5));
        let bounce = bounce_on.neg_y - sun_off.neg_y;
        assert!(bounce.min_element() > 0.0);
        assert!((bounce_twice.neg_y - sun_off.neg_y).abs_diff_eq(bounce * 2.0, 1e-5));
    }
}
