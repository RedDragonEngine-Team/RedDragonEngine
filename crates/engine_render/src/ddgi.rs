//! Mandato 22.01 Final — Fase F (DragonGI: Multi-Bounce DDGI with Chebyshev Visibility Moments,
//! Probe Relocation/Classification, Temporal Hysteresis, Cascaded Volumes & Emissive Surface GI).

use crate::gi::GiAmbientCube;
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DdgiProbeState {
    Active,
    Relocated,
    InsideGeometry,
    Inactive,
}

/// Single DDGI probe storing 6-axis directional irradiance + Chebyshev visibility distance moments `(mean_d, mean_d²)`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct DdgiProbe {
    pub base_pos: Vec3,
    pub relocated_offset: Vec3,
    pub state: DdgiProbeState,
    /// `[+X, -X, +Y, -Y, +Z, -Z]` linear irradiance
    pub irradiance: [Vec3; 6],
    /// Chebyshev mean distance `E[d]` along each axis
    pub dist_mean: [f32; 6],
    /// Chebyshev mean squared distance `E[d²]` along each axis
    pub dist_sq_mean: [f32; 6],
}

impl DdgiProbe {
    pub fn new(pos: Vec3) -> Self {
        Self {
            base_pos: pos,
            relocated_offset: Vec3::ZERO,
            state: DdgiProbeState::Active,
            irradiance: [Vec3::ZERO; 6],
            dist_mean: [8.0; 6],
            dist_sq_mean: [64.0; 6],
        }
    }

    #[inline]
    pub fn world_pos(&self) -> Vec3 {
        self.base_pos + self.relocated_offset
    }

    /// Evaluates directional irradiance along surface normal `n`.
    pub fn eval_irradiance(&self, n: Vec3) -> Vec3 {
        let d = n.normalize_or_zero();
        let n2 = d * d;
        let ix = if d.x >= 0.0 {
            self.irradiance[0]
        } else {
            self.irradiance[1]
        };
        let iy = if d.y >= 0.0 {
            self.irradiance[2]
        } else {
            self.irradiance[3]
        };
        let iz = if d.z >= 0.0 {
            self.irradiance[4]
        } else {
            self.irradiance[5]
        };
        ix * n2.x + iy * n2.y + iz * n2.z
    }

    /// Chebyshev upper-bound visibility test (Majercik 2019) to eliminate light leaking through walls/floors.
    #[inline]
    pub fn chebyshev_visibility(&self, dir_from_probe: Vec3, dist: f32) -> f32 {
        let d = dir_from_probe.normalize_or_zero();
        let n2 = d * d;
        let mean = (if d.x >= 0.0 {
            self.dist_mean[0]
        } else {
            self.dist_mean[1]
        }) * n2.x
            + (if d.y >= 0.0 {
                self.dist_mean[2]
            } else {
                self.dist_mean[3]
            }) * n2.y
            + (if d.z >= 0.0 {
                self.dist_mean[4]
            } else {
                self.dist_mean[5]
            }) * n2.z;
        let sq_mean = (if d.x >= 0.0 {
            self.dist_sq_mean[0]
        } else {
            self.dist_sq_mean[1]
        }) * n2.x
            + (if d.y >= 0.0 {
                self.dist_sq_mean[2]
            } else {
                self.dist_sq_mean[3]
            }) * n2.y
            + (if d.z >= 0.0 {
                self.dist_sq_mean[4]
            } else {
                self.dist_sq_mean[5]
            }) * n2.z;
        if dist <= mean {
            return 1.0;
        }
        let variance = (sq_mean - mean * mean).max(0.001);
        let diff = dist - mean;
        let cheb = variance / (variance + diff * diff);
        (cheb * cheb * cheb).clamp(0.02, 1.0)
    }
}

/// Scene AABB geometry + material sample used by DDGI probe ray-marching (works on all GPUs, CPU/Raster fallback).
#[derive(Debug, Clone, Copy)]
pub struct DdgiSceneBox {
    pub center: Vec3,
    pub half_extents: Vec3,
    pub albedo: Vec3,
    pub emissive: Vec3,
}

/// Camera-relative Multi-Bounce DDGI Cascade Volume (§27–§31).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DdgiCascadeVolume {
    pub origin: Vec3,
    pub spacing: Vec3,
    pub dims: [usize; 3],
    pub hysteresis: f32,
    pub normal_bias: f32,
    pub view_bias: f32,
    pub multi_bounce_gain: f32,
    pub probes: Vec<DdgiProbe>,
    pub bounce_generation: u32,
}

impl DdgiCascadeVolume {
    pub fn new(origin: Vec3, spacing: Vec3, dims: [usize; 3]) -> Self {
        let mut probes = Vec::with_capacity(dims[0] * dims[1] * dims[2]);
        for z in 0..dims[2] {
            for y in 0..dims[1] {
                for x in 0..dims[0] {
                    let p = origin
                        + Vec3::new(
                            x as f32 * spacing.x,
                            y as f32 * spacing.y,
                            z as f32 * spacing.z,
                        );
                    probes.push(DdgiProbe::new(p));
                }
            }
        }
        Self {
            origin,
            spacing,
            dims,
            hysteresis: 0.85,
            normal_bias: 0.12,
            view_bias: 0.18,
            multi_bounce_gain: 0.85,
            probes,
            bounce_generation: 0,
        }
    }

    #[inline]
    fn idx(&self, x: usize, y: usize, z: usize) -> usize {
        (z * self.dims[1] + y) * self.dims[0] + x
    }

    /// Relocates probes that lie inside solid AABBs out toward the nearest face (§28).
    pub fn relocate_probes(&mut self, boxes: &[DdgiSceneBox]) {
        let max_off = self.spacing * 0.42;
        for probe in &mut self.probes {
            let p = probe.base_pos;
            let mut inside = false;
            let mut push = Vec3::ZERO;
            for b in boxes {
                let rel = p - b.center;
                let pen = b.half_extents - rel.abs();
                if pen.x > 0.0 && pen.y > 0.0 && pen.z > 0.0 {
                    inside = true;
                    // Push out along minimum penetration axis
                    if pen.x <= pen.y && pen.x <= pen.z {
                        push.x += rel.x.signum() * (pen.x + 0.15);
                    } else if pen.y <= pen.z {
                        push.y += rel.y.signum() * (pen.y + 0.15);
                    } else {
                        push.z += rel.z.signum() * (pen.z + 0.15);
                    }
                }
            }
            if inside {
                let clamped = push.clamp(-max_off, max_off);
                probe.relocated_offset = clamped;
                probe.state = if push.length() <= max_off.length() {
                    DdgiProbeState::Relocated
                } else {
                    DdgiProbeState::InsideGeometry
                };
            } else {
                probe.relocated_offset = Vec3::ZERO;
                probe.state = DdgiProbeState::Active;
            }
        }
    }

    /// Progressive multi-bounce DDGI update: casts 6 cardinal + 8 diagonal rays per probe against scene AABBs,
    /// accumulating direct light + emissive surfaces + **previous-frame DDGI irradiance** (infinite-bounce convergence!).
    pub fn update_multi_bounce(
        &mut self,
        boxes: &[DdgiSceneBox],
        sun_dir: Vec3,
        sun_radiance: Vec3,
        sky_radiance: Vec3,
    ) {
        let prev_snapshot = self.clone();
        let dirs = [
            Vec3::X,
            Vec3::NEG_X,
            Vec3::Y,
            Vec3::NEG_Y,
            Vec3::Z,
            Vec3::NEG_Z,
            Vec3::new(1.0, 1.0, 1.0).normalize(),
            Vec3::new(-1.0, 1.0, 1.0).normalize(),
            Vec3::new(1.0, -1.0, 1.0).normalize(),
            Vec3::new(-1.0, -1.0, 1.0).normalize(),
            Vec3::new(1.0, 1.0, -1.0).normalize(),
            Vec3::new(-1.0, 1.0, -1.0).normalize(),
            Vec3::new(1.0, -1.0, -1.0).normalize(),
            Vec3::new(-1.0, -1.0, -1.0).normalize(),
        ];
        let alpha = if self.bounce_generation == 0 {
            1.0
        } else {
            1.0 - self.hysteresis.clamp(0.0, 0.98)
        };
        let sun_n = sun_dir.normalize_or_zero();

        for probe in &mut self.probes {
            if probe.state == DdgiProbeState::InsideGeometry {
                continue;
            }
            let ro = probe.world_pos();
            let mut irr_acc = [Vec3::ZERO; 6];
            let mut w_acc = [0.0f32; 6];
            let mut d_acc = [0.0f32; 6];
            let mut d2_acc = [0.0f32; 6];

            for &rd in &dirs {
                let mut best_t = 24.0f32;
                let mut hit_box: Option<(DdgiSceneBox, Vec3)> = None;
                for &b in boxes {
                    if let Some((t, n_hit)) =
                        ray_aabb_hit(ro, rd, b.center - b.half_extents, b.center + b.half_extents)
                    {
                        if t > 0.05 && t < best_t {
                            best_t = t;
                            hit_box = Some((b, n_hit));
                        }
                    }
                }
                let rad = if let Some((b, n_hit)) = hit_box {
                    let hit_p = ro + rd * best_t;
                    let ndl = n_hit.dot(sun_n).max(0.0);
                    let direct = b.albedo * (1.0 / std::f32::consts::PI) * sun_radiance * ndl;
                    // Multi-bounce feedback from previous DDGI frame + Emissive surface GI (§27, §31)!
                    let prev_gi = prev_snapshot.sample_irradiance(hit_p, n_hit, -rd);
                    let multi_bounce =
                        b.albedo * (1.0 / std::f32::consts::PI) * prev_gi * self.multi_bounce_gain;
                    direct + multi_bounce + b.emissive
                } else {
                    if rd.y > 0.0 {
                        sky_radiance * (0.4 + 0.6 * rd.y)
                    } else {
                        sky_radiance * 0.12
                    }
                };

                // Project onto 6 cardinal axes
                let axes = [
                    (0, rd.x.max(0.0)),
                    (1, (-rd.x).max(0.0)),
                    (2, rd.y.max(0.0)),
                    (3, (-rd.y).max(0.0)),
                    (4, rd.z.max(0.0)),
                    (5, (-rd.z).max(0.0)),
                ];
                for (ax, w) in axes {
                    if w > 0.0 {
                        irr_acc[ax] += rad * w;
                        d_acc[ax] += best_t * w;
                        d2_acc[ax] += (best_t * best_t) * w;
                        w_acc[ax] += w;
                    }
                }
            }

            for ax in 0..6 {
                if w_acc[ax] > 1e-4 {
                    let new_irr = irr_acc[ax] / w_acc[ax];
                    let new_d = d_acc[ax] / w_acc[ax];
                    let new_d2 = d2_acc[ax] / w_acc[ax];
                    probe.irradiance[ax] = probe.irradiance[ax].lerp(new_irr, alpha);
                    probe.dist_mean[ax] += (new_d - probe.dist_mean[ax]) * alpha;
                    probe.dist_sq_mean[ax] += (new_d2 - probe.dist_sq_mean[ax]) * alpha;
                }
            }
        }
        self.bounce_generation = self.bounce_generation.wrapping_add(1);
    }

    /// Trilinearly interpolates DDGI irradiance with normal/view bias & Chebyshev visibility weights (§28).
    pub fn sample_irradiance(&self, world_pos: Vec3, normal: Vec3, view_dir: Vec3) -> Vec3 {
        let biased = world_pos + normal * self.normal_bias + view_dir * self.view_bias;
        let rel = (biased - self.origin) / self.spacing.max(Vec3::splat(0.1));
        let bx = (rel.x.floor() as isize).clamp(0, self.dims[0] as isize - 2) as usize;
        let by = (rel.y.floor() as isize).clamp(0, self.dims[1] as isize - 2) as usize;
        let bz = (rel.z.floor() as isize).clamp(0, self.dims[2] as isize - 2) as usize;
        let f = Vec3::new(
            (rel.x - bx as f32).clamp(0.0, 1.0),
            (rel.y - by as f32).clamp(0.0, 1.0),
            (rel.z - bz as f32).clamp(0.0, 1.0),
        );

        let mut acc = Vec3::ZERO;
        let mut w_sum = 0.0f32;
        for dz in 0..=1 {
            for dy in 0..=1 {
                for dx in 0..=1 {
                    let p = &self.probes[self.idx(bx + dx, by + dy, bz + dz)];
                    if p.state == DdgiProbeState::InsideGeometry {
                        continue;
                    }
                    let trilin = (if dx == 1 { f.x } else { 1.0 - f.x })
                        * (if dy == 1 { f.y } else { 1.0 - f.y })
                        * (if dz == 1 { f.z } else { 1.0 - f.z });
                    let to_p = p.world_pos() - world_pos;
                    let dist = to_p.length().max(0.01);
                    let dir_to_p = to_p / dist;
                    let smooth_backface = ((dir_to_p.dot(normal) + 1.0) * 0.5).powi(2) + 0.05;
                    let vis = p.chebyshev_visibility(-dir_to_p, dist);
                    let w = (trilin * smooth_backface * vis).max(1e-5);
                    acc += p.eval_irradiance(normal) * w;
                    w_sum += w;
                }
            }
        }
        if w_sum > 1e-5 {
            acc / w_sum
        } else {
            Vec3::ZERO
        }
    }

    /// Exports a 6-axis `GiAmbientCube` at `focus_pos` for direct Vulkan Raster uniform upload.
    pub fn sample_ambient_cube(&self, focus_pos: Vec3) -> GiAmbientCube {
        GiAmbientCube {
            pos_x: self.sample_irradiance(focus_pos, Vec3::X, Vec3::X),
            neg_x: self.sample_irradiance(focus_pos, Vec3::NEG_X, Vec3::NEG_X),
            pos_y: self.sample_irradiance(focus_pos, Vec3::Y, Vec3::Y),
            neg_y: self.sample_irradiance(focus_pos, Vec3::NEG_Y, Vec3::NEG_Y),
            pos_z: self.sample_irradiance(focus_pos, Vec3::Z, Vec3::Z),
            neg_z: self.sample_irradiance(focus_pos, Vec3::NEG_Z, Vec3::NEG_Z),
        }
    }
}

fn ray_aabb_hit(ro: Vec3, rd: Vec3, bmin: Vec3, bmax: Vec3) -> Option<(f32, Vec3)> {
    let inv = Vec3::new(
        if rd.x.abs() > 1e-6 { 1.0 / rd.x } else { 1e9 },
        if rd.y.abs() > 1e-6 { 1.0 / rd.y } else { 1e9 },
        if rd.z.abs() > 1e-6 { 1.0 / rd.z } else { 1e9 },
    );
    let t0 = (bmin - ro) * inv;
    let t1 = (bmax - ro) * inv;
    let tmin_v = t0.min(t1);
    let tmax_v = t0.max(t1);
    let tmin = tmin_v.max_element();
    let tmax = tmax_v.min_element();
    if tmax < 0.0 || tmin > tmax || tmin <= 0.0 {
        return None;
    }
    let n = if tmin_v.x >= tmin_v.y && tmin_v.x >= tmin_v.z {
        Vec3::new(-rd.x.signum(), 0.0, 0.0)
    } else if tmin_v.y >= tmin_v.z {
        Vec3::new(0.0, -rd.y.signum(), 0.0)
    } else {
        Vec3::new(0.0, 0.0, -rd.z.signum())
    };
    Some((tmin, n))
}

// ============================================================================
// MANDATO 31 WS03 — CASCADED DDGI PROBE HIERARCHY (NEAR / MID / FAR),
// WORLD-SPACE RADIANCE CACHE & REACTIVE DYNAMIC GI INVALIDATION
// ============================================================================

/// 3-Cascade Camera-Centered DDGI Hierarchy (`Near 1.5m`, `Mid 5.0m`, `Far 18.0m` spacing)
/// with smooth distance blending and instant dynamic-change invalidation (`WS03`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CascadedDdgiHierarchy {
    pub near: DdgiCascadeVolume,
    pub mid: DdgiCascadeVolume,
    pub far: DdgiCascadeVolume,
    pub reactive_frames_remaining: u32,
}

impl CascadedDdgiHierarchy {
    pub fn around_camera(cam_pos: Vec3) -> Self {
        let mk = |spacing: f32, dims: [usize; 3]| {
            let half = Vec3::new(
                (dims[0] as f32 - 1.0) * 0.5 * spacing,
                (dims[1] as f32 - 1.0) * 0.5 * spacing,
                (dims[2] as f32 - 1.0) * 0.5 * spacing,
            );
            DdgiCascadeVolume::new(cam_pos - half, Vec3::splat(spacing), dims)
        };
        Self {
            near: mk(1.5, [6, 4, 6]),
            mid: mk(5.0, [6, 4, 6]),
            far: mk(18.0, [6, 3, 6]),
            reactive_frames_remaining: 0,
        }
    }

    /// Triggered when lights, doors, or large occluders move: lowers hysteresis for 4 frames
    /// so indirect lighting responds immediately without multi-second lag (`WS03`).
    pub fn notify_dynamic_scene_change(&mut self) {
        self.reactive_frames_remaining = 4;
        for c in [&mut self.near, &mut self.mid, &mut self.far] {
            c.hysteresis = 0.25;
        }
    }

    pub fn update_all(
        &mut self,
        boxes: &[DdgiSceneBox],
        sun_dir: Vec3,
        sun_rad: Vec3,
        sky_rad: Vec3,
    ) {
        for c in [&mut self.near, &mut self.mid, &mut self.far] {
            c.relocate_probes(boxes);
            c.update_multi_bounce(boxes, sun_dir, sun_rad, sky_rad);
        }
        if self.reactive_frames_remaining > 0 {
            self.reactive_frames_remaining -= 1;
            if self.reactive_frames_remaining == 0 {
                for c in [&mut self.near, &mut self.mid, &mut self.far] {
                    c.hysteresis = 0.85;
                }
            }
        }
    }

    /// Samples blended multi-cascade irradiance at `world_pos` without cascade seam jumps.
    pub fn sample_blended_irradiance(&self, world_pos: Vec3, normal: Vec3, cam_pos: Vec3) -> Vec3 {
        let view_dir = (cam_pos - world_pos).normalize_or_zero();
        let dist = world_pos.distance(cam_pos);
        let near_r = self.near.spacing.x * (self.near.dims[0] as f32 * 0.45);
        let mid_r = self.mid.spacing.x * (self.mid.dims[0] as f32 * 0.45);
        if dist <= near_r * 0.75 {
            self.near.sample_irradiance(world_pos, normal, view_dir)
        } else if dist <= near_r {
            let t = ((dist - near_r * 0.75) / (near_r * 0.25)).clamp(0.0, 1.0);
            self.near
                .sample_irradiance(world_pos, normal, view_dir)
                .lerp(self.mid.sample_irradiance(world_pos, normal, view_dir), t)
        } else if dist <= mid_r * 0.8 {
            self.mid.sample_irradiance(world_pos, normal, view_dir)
        } else {
            let t = ((dist - mid_r * 0.8) / (mid_r * 0.2).max(0.1)).clamp(0.0, 1.0);
            self.mid
                .sample_irradiance(world_pos, normal, view_dir)
                .lerp(self.far.sample_irradiance(world_pos, normal, view_dir), t)
        }
    }
}

/// World-Space Spatial Hash Radiance Cache (`WS03`) caching multi-bounce radiance keyed by quantized
/// `(cell_x, cell_y, cell_z, normal_octant)` with exponential moving average & instant invalidation.
#[derive(Debug, Clone, Default)]
pub struct WorldSpaceRadianceCache {
    pub cell_size_m: f32,
    cells: std::collections::HashMap<(i32, i32, i32, u8), (Vec3, u32)>,
}

impl WorldSpaceRadianceCache {
    pub fn new(cell_size_m: f32) -> Self {
        Self {
            cell_size_m: cell_size_m.max(0.25),
            cells: std::collections::HashMap::new(),
        }
    }

    #[inline]
    fn key(&self, pos: Vec3, normal: Vec3) -> (i32, i32, i32, u8) {
        let inv = 1.0 / self.cell_size_m;
        let oct = ((normal.x >= 0.0) as u8)
            | (((normal.y >= 0.0) as u8) << 1)
            | (((normal.z >= 0.0) as u8) << 2);
        (
            (pos.x * inv).floor() as i32,
            (pos.y * inv).floor() as i32,
            (pos.z * inv).floor() as i32,
            oct,
        )
    }

    pub fn inject_sample(&mut self, pos: Vec3, normal: Vec3, radiance: Vec3) {
        let k = self.key(pos, normal);
        let entry = self.cells.entry(k).or_insert((radiance, 0));
        entry.1 = (entry.1 + 1).min(32);
        let alpha = 1.0 / entry.1 as f32;
        entry.0 = entry.0.lerp(radiance, alpha);
    }

    pub fn query(&self, pos: Vec3, normal: Vec3) -> Option<Vec3> {
        self.cells.get(&self.key(pos, normal)).map(|&(r, _)| r)
    }

    pub fn invalidate_aabb(&mut self, min: Vec3, max: Vec3) -> usize {
        let inv = 1.0 / self.cell_size_m;
        let cmin = (
            (min.x * inv).floor() as i32,
            (min.y * inv).floor() as i32,
            (min.z * inv).floor() as i32,
        );
        let cmax = (
            (max.x * inv).ceil() as i32,
            (max.y * inv).ceil() as i32,
            (max.z * inv).ceil() as i32,
        );
        let before = self.cells.len();
        self.cells.retain(|&(x, y, z, _), _| {
            x < cmin.0 || x > cmax.0 || y < cmin.1 || y > cmax.1 || z < cmin.2 || z > cmax.2
        });
        before - self.cells.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ddgi_multi_bounce_convergence_emissive_gi_and_probe_relocation() {
        let mut ddgi =
            DdgiCascadeVolume::new(Vec3::new(-2.0, 0.5, -2.0), Vec3::splat(2.0), [3, 2, 3]);
        // Red emissive wall at x = -2.0 + white floor at y = 0.0 + solid obstacle overlapping probe (0,0,0)
        let boxes = vec![
            DdgiSceneBox {
                center: Vec3::new(-3.0, 2.0, 0.0),
                half_extents: Vec3::new(0.5, 3.0, 4.0),
                albedo: Vec3::new(0.85, 0.08, 0.08),
                emissive: Vec3::new(3.0, 0.2, 0.1),
            },
            DdgiSceneBox {
                center: Vec3::new(0.0, -0.2, 0.0),
                half_extents: Vec3::new(4.0, 0.2, 4.0),
                albedo: Vec3::splat(0.75),
                emissive: Vec3::ZERO,
            },
            DdgiSceneBox {
                center: Vec3::new(-2.0, 0.5, -2.0),
                half_extents: Vec3::splat(0.35),
                albedo: Vec3::splat(0.5),
                emissive: Vec3::ZERO,
            },
        ];
        ddgi.relocate_probes(&boxes);
        assert_eq!(
            ddgi.probes[0].state,
            DdgiProbeState::Relocated,
            "Probe inside obstacle must relocate"
        );

        // Bounce 1 vs Multi-bounce (4 iterations)
        ddgi.update_multi_bounce(
            &boxes,
            Vec3::new(0.3, 0.9, 0.2).normalize(),
            Vec3::splat(3.0),
            Vec3::new(0.3, 0.5, 0.8),
        );
        let b1 = ddgi.sample_irradiance(Vec3::new(0.0, 1.0, 0.0), Vec3::NEG_X, Vec3::Z);
        for _ in 0..4 {
            ddgi.update_multi_bounce(
                &boxes,
                Vec3::new(0.3, 0.9, 0.2).normalize(),
                Vec3::splat(3.0),
                Vec3::new(0.3, 0.5, 0.8),
            );
        }
        let b5 = ddgi.sample_irradiance(Vec3::new(0.0, 1.0, 0.0), Vec3::NEG_X, Vec3::Z);
        assert!(
            b1.x > b1.z * 2.0,
            "Emissive red wall must bleed red onto -X facing surfaces: {b1:?}"
        );
        assert!(
            b5.length() >= b1.length() * 0.95 && b5.is_finite(),
            "Multi-bounce DDGI must converge stably: {b5:?}"
        );
    }

    #[test]
    fn mandato31_cascaded_ddgi_reactive_invalidation_and_radiance_cache() {
        let mut hier = CascadedDdgiHierarchy::around_camera(Vec3::ZERO);
        let mut boxes = vec![DdgiSceneBox {
            center: Vec3::new(0.0, 2.0, -3.0),
            half_extents: Vec3::new(4.0, 3.0, 0.4),
            albedo: Vec3::new(0.1, 0.8, 0.2),
            emissive: Vec3::new(0.0, 2.5, 0.2),
        }];
        hier.update_all(&boxes, Vec3::Y, Vec3::splat(2.0), Vec3::splat(0.3));
        let before =
            hier.sample_blended_irradiance(Vec3::new(0.0, 1.0, -1.0), Vec3::NEG_Z, Vec3::ZERO);

        // Dynamic light/emissive change -> notify reactive GI invalidation
        boxes[0].emissive = Vec3::new(5.0, 0.1, 0.1);
        hier.notify_dynamic_scene_change();
        hier.update_all(&boxes, Vec3::Y, Vec3::splat(2.0), Vec3::splat(0.3));
        let after =
            hier.sample_blended_irradiance(Vec3::new(0.0, 1.0, -1.0), Vec3::NEG_Z, Vec3::ZERO);
        assert!(after.x > before.x * 2.5, "Reactive cascaded DDGI must immediately reflect dynamic scene change: {before:?} -> {after:?}");

        let mut rc = WorldSpaceRadianceCache::new(1.0);
        rc.inject_sample(Vec3::new(1.2, 0.5, -2.1), Vec3::Y, Vec3::new(2.0, 1.0, 0.5));
        assert!(rc.query(Vec3::new(1.4, 0.7, -2.3), Vec3::Y).is_some());
        assert_eq!(
            rc.invalidate_aabb(Vec3::new(0.5, 0.0, -3.0), Vec3::new(2.0, 1.0, -1.5)),
            1
        );
        assert!(rc.query(Vec3::new(1.4, 0.7, -2.3), Vec3::Y).is_none());
    }
}
