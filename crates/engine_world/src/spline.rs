//! Advanced Spline & Linear Level Design Tools (`engine_world::spline`).
//!
//! Supports Linear, Catmull-Rom, and Cubic Bézier curves (open or closed) with:
//! - Variable width, banking angle, and up-stabilized orthonormal frames
//! - Uniform arc-length sampling for instance scattering (lamps, fences, trees, NPC/camera paths)
//! - Procedural 3D ribbon / road / sidewalk / river / cable mesh extrusion (`extrude_ribbon_mesh`)

use engine_core::mesh::{MeshData, Vertex};
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SplineKind {
    Linear,
    CatmullRom,
    CubicBezier,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SplineControlPoint {
    pub position: Vec3,
    pub width: f32,
    pub bank_deg: f32,
    /// Optional outgoing handle offset for CubicBezier mode.
    pub handle_out: Vec3,
}

impl SplineControlPoint {
    pub fn new(position: Vec3, width: f32) -> Self {
        Self {
            position,
            width: width.max(0.05),
            bank_deg: 0.0,
            handle_out: Vec3::ZERO,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SplineSample {
    pub position: Vec3,
    pub tangent: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub width: f32,
    pub distance_m: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Spline {
    pub name: String,
    pub kind: SplineKind,
    pub closed: bool,
    pub points: Vec<SplineControlPoint>,
}

impl Spline {
    pub fn new(name: impl Into<String>, kind: SplineKind, closed: bool) -> Self {
        Self {
            name: name.into(),
            kind,
            closed,
            points: Vec::new(),
        }
    }

    pub fn add_point(&mut self, pos: Vec3, width: f32, bank_deg: f32) {
        self.points.push(SplineControlPoint {
            position: pos,
            width: width.max(0.05),
            bank_deg,
            handle_out: Vec3::ZERO,
        });
    }

    fn segment_count(&self) -> usize {
        if self.points.len() < 2 {
            0
        } else if self.closed {
            self.points.len()
        } else {
            self.points.len() - 1
        }
    }

    fn idx(&self, i: isize) -> usize {
        let n = self.points.len() as isize;
        if self.closed {
            i.rem_euclid(n) as usize
        } else {
            i.clamp(0, n - 1) as usize
        }
    }

    /// Evaluates `(position, width, bank_deg)` at normalized parameter `u in 0.0..=1.0`.
    pub fn evaluate_raw(&self, u: f32) -> (Vec3, f32, f32) {
        let segs = self.segment_count();
        if segs == 0 {
            let p = self
                .points
                .first()
                .copied()
                .unwrap_or_else(|| SplineControlPoint::new(Vec3::ZERO, 1.0));
            return (p.position, p.width, p.bank_deg);
        }
        let u = if u.is_finite() {
            u.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let scaled = u * segs as f32;
        let seg = (scaled.floor() as usize).min(segs - 1);
        let t = (scaled - seg as f32).clamp(0.0, 1.0);

        let i1 = self.idx(seg as isize);
        let i2 = self.idx(seg as isize + 1);
        let p1 = self.points[i1];
        let p2 = self.points[i2];
        let width = p1.width + (p2.width - p1.width) * t;
        let bank = p1.bank_deg + (p2.bank_deg - p1.bank_deg) * t;

        let pos = match self.kind {
            SplineKind::Linear => p1.position.lerp(p2.position, t),
            SplineKind::CatmullRom => {
                let p0 = self.points[self.idx(seg as isize - 1)].position;
                let p3 = self.points[self.idx(seg as isize + 2)].position;
                let t2 = t * t;
                let t3 = t2 * t;
                0.5 * ((2.0 * p1.position)
                    + (-p0 + p2.position) * t
                    + (2.0 * p0 - 5.0 * p1.position + 4.0 * p2.position - p3) * t2
                    + (-p0 + 3.0 * p1.position - 3.0 * p2.position + p3) * t3)
            }
            SplineKind::CubicBezier => {
                let c1 = if p1.handle_out.length_squared() > 1e-6 {
                    p1.position + p1.handle_out
                } else {
                    p1.position.lerp(p2.position, 0.33)
                };
                let c2 = if p2.handle_out.length_squared() > 1e-6 {
                    p2.position - p2.handle_out
                } else {
                    p1.position.lerp(p2.position, 0.67)
                };
                let inv = 1.0 - t;
                p1.position * (inv * inv * inv)
                    + c1 * (3.0 * inv * inv * t)
                    + c2 * (3.0 * inv * t * t)
                    + p2.position * (t * t * t)
            }
        };
        (pos, width, bank)
    }

    /// Samples the spline with full orthonormal frames and cumulative arc-length distances.
    pub fn sample_frames(&self, steps: usize) -> Vec<SplineSample> {
        let steps = steps.max(2);
        let mut out = Vec::with_capacity(steps + 1);
        let mut dist = 0.0f32;
        let mut prev_pos = self.evaluate_raw(0.0).0;

        for i in 0..=steps {
            let u = i as f32 / steps as f32;
            let (pos, width, bank_deg) = self.evaluate_raw(u);
            if i > 0 {
                dist += pos.distance(prev_pos);
            }
            prev_pos = pos;
            let eps = 0.002;
            let p_prev = self.evaluate_raw((u - eps).max(0.0)).0;
            let p_next = self.evaluate_raw((u + eps).min(1.0)).0;
            let tangent = (p_next - p_prev).normalize_or_zero();
            let tangent = if tangent.length_squared() < 1e-6 {
                Vec3::Z
            } else {
                tangent
            };
            let ref_up = if tangent.y.abs() > 0.95 {
                Vec3::X
            } else {
                Vec3::Y
            };
            let base_right = tangent.cross(ref_up).normalize_or_zero();
            let base_up = base_right.cross(tangent).normalize_or_zero();
            let safe_bank = if bank_deg.is_finite() { bank_deg } else { 0.0 };
            let bank_q = Quat::from_axis_angle(tangent, safe_bank.to_radians());
            out.push(SplineSample {
                position: pos,
                tangent,
                right: (bank_q * base_right).normalize_or_zero(),
                up: (bank_q * base_up).normalize_or_zero(),
                width,
                distance_m: dist,
            });
        }
        out
    }

    /// Total approximate arc length in meters.
    pub fn arc_length(&self, steps: usize) -> f32 {
        self.sample_frames(steps)
            .last()
            .map(|s| s.distance_m)
            .unwrap_or(0.0)
    }

    /// Scatters oriented transforms along the spline every `spacing_m` meters at `lateral_offset_m`.
    pub fn scatter_instances(&self, spacing_m: f32, lateral_offset_m: f32) -> Vec<(Vec3, Quat)> {
        let frames = self.sample_frames(96);
        let spacing = spacing_m.max(0.25);
        let mut out = Vec::new();
        let mut next_d = 0.0f32;
        for f in &frames {
            if f.distance_m >= next_d {
                let pos = f.position + f.right * lateral_offset_m;
                let yaw = f.tangent.x.atan2(f.tangent.z);
                out.push((pos, Quat::from_rotation_y(yaw)));
                next_d += spacing;
            }
        }
        out
    }

    /// Extrudes a 3D road / sidewalk / river / bridge ribbon mesh along the spline with UV tiling.
    pub fn extrude_ribbon_mesh(&self, steps: usize, thickness_m: f32) -> MeshData {
        let frames = self.sample_frames(steps.max(4));
        let mut vertices = Vec::with_capacity(frames.len() * 2);
        let mut indices = Vec::with_capacity(frames.len() * 6);
        let y_off = thickness_m.max(0.0);

        for f in &frames {
            let half_w = f.width * 0.5;
            let left = f.position - f.right * half_w + f.up * y_off;
            let right = f.position + f.right * half_w + f.up * y_off;
            let v_coord = f.distance_m / f.width.max(1.0);
            vertices.push(Vertex {
                position: left.to_array(),
                normal: f.up.to_array(),
                uv: [0.0, v_coord],
                color: [1.0; 4],
            });
            vertices.push(Vertex {
                position: right.to_array(),
                normal: f.up.to_array(),
                uv: [1.0, v_coord],
                color: [1.0; 4],
            });
        }
        for i in 0..frames.len().saturating_sub(1) {
            let b = (i * 2) as u32;
            indices.extend_from_slice(&[b, b + 1, b + 3, b, b + 3, b + 2]);
        }
        MeshData::new(&self.name, vertices, indices)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_catmull_rom_spline_road_extrusion_and_scattering() {
        let mut road = Spline::new("Road_Main", SplineKind::CatmullRom, false);
        road.add_point(Vec3::new(0.0, 0.0, 0.0), 6.0, 0.0);
        road.add_point(Vec3::new(10.0, 0.5, 12.0), 6.0, 4.0);
        road.add_point(Vec3::new(24.0, 0.0, 18.0), 6.5, 0.0);
        let len = road.arc_length(48);
        assert!(
            len > 28.0 && len < 40.0,
            "Unexpected road arc length: {}",
            len
        );

        let mesh = road.extrude_ribbon_mesh(24, 0.05);
        assert_eq!(mesh.vertices.len(), 50);
        assert_eq!(mesh.indices.len(), 24 * 6);

        let lamps = road.scatter_instances(6.0, 3.4);
        assert!(
            lamps.len() >= 4,
            "Should scatter street lamps uniformly along road"
        );
    }
}
