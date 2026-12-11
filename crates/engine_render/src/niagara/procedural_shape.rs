//! Universal Procedural Shape Engine: Deformation Stack, Shape Morphing, Cross-Section Profiles,
//! Catmull-Rom 3D Splines, Particle Dispersion/Reassembly, Modulators & Safe Math Expressions (`Mandato 15B §9–§22`).

use crate::niagara::nextgen_vfx::VfxCurve;
use engine_core::mesh::{MeshData, Vertex};
use glam::{Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};

// ============================================================================
// 1. UNIVERSAL DEFORMATION STACK (§11)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum DeformationOp {
    Translate {
        offset: [f32; 3],
        weight: f32,
    },
    Scale {
        scale: [f32; 3],
        weight: f32,
    },
    Stretch {
        axis: [f32; 3],
        factor: f32,
        weight: f32,
    },
    Twist {
        angle_deg_per_unit: f32,
        weight: f32,
    },
    Bend {
        curvature: f32,
        weight: f32,
    },
    Taper {
        top_scale: f32,
        height: f32,
        weight: f32,
    },
    Inflate {
        amount: f32,
        weight: f32,
    },
    Wave {
        amplitude: f32,
        frequency: f32,
        speed: f32,
        weight: f32,
    },
    Swirl {
        strength: f32,
        falloff: f32,
        weight: f32,
    },
    NoiseDisplace {
        amplitude: f32,
        frequency: f32,
        speed: f32,
        weight: f32,
    },
}

/// Applies an ordered stack of composable, animatable, NaN-safe deformations to `mesh` in-place.
pub fn apply_deformation_stack(mesh: &mut MeshData, stack: &[DeformationOp], time_s: f32) {
    if stack.is_empty() || mesh.vertices.is_empty() {
        return;
    }
    for op in stack {
        for v in &mut mesh.vertices {
            let p = Vec3::from_array(v.position);
            let n = Vec3::from_array(v.normal);
            let next = match *op {
                DeformationOp::Translate { offset, weight } => {
                    p + Vec3::from_array(offset) * weight
                }
                DeformationOp::Scale { scale, weight } => {
                    p.lerp(p * Vec3::from_array(scale), weight.clamp(0.0, 1.0))
                }
                DeformationOp::Stretch {
                    axis,
                    factor,
                    weight,
                } => {
                    let ax = Vec3::from_array(axis).normalize_or_zero();
                    let proj = p.dot(ax);
                    p + ax * (proj * (factor - 1.0) * weight)
                }
                DeformationOp::Twist {
                    angle_deg_per_unit,
                    weight,
                } => {
                    let ang = (p.y * angle_deg_per_unit * weight).to_radians();
                    Quat::from_rotation_y(ang) * p
                }
                DeformationOp::Bend { curvature, weight } => {
                    let ang = p.y * curvature * weight;
                    let (s, c) = ang.sin_cos();
                    Vec3::new(p.x * c - p.y * s, p.x * s + p.y * c, p.z)
                }
                DeformationOp::Taper {
                    top_scale,
                    height,
                    weight,
                } => {
                    let h = height.max(0.01);
                    let t = (p.y / h).clamp(0.0, 1.0);
                    let s = 1.0 + (top_scale - 1.0) * t * weight;
                    Vec3::new(p.x * s, p.y, p.z * s)
                }
                DeformationOp::Inflate { amount, weight } => p + n * (amount * weight),
                DeformationOp::Wave {
                    amplitude,
                    frequency,
                    speed,
                    weight,
                } => {
                    let disp = (p.y * frequency + time_s * speed).sin() * amplitude * weight;
                    p + n * disp
                }
                DeformationOp::Swirl {
                    strength,
                    falloff,
                    weight,
                } => {
                    let r = p.x.hypot(p.z);
                    let ang = strength * weight * (-r * falloff.max(0.0)).exp();
                    Quat::from_rotation_y(ang) * p
                }
                DeformationOp::NoiseDisplace {
                    amplitude,
                    frequency,
                    speed,
                    weight,
                } => {
                    let d = ((p.x * frequency + time_s * speed).sin()
                        * (p.y * frequency * 1.3 - time_s * speed).cos()
                        + (p.z * frequency * 0.9 + time_s).sin())
                        * 0.5
                        * amplitude
                        * weight;
                    p + n * d
                }
            };
            if next.is_finite() {
                v.position = next.to_array();
            }
        }
    }
    mesh.recalculate_bounds();
}

// ============================================================================
// 2. SHAPE MORPHING & PARTICLE DISPERSION / REASSEMBLY (§12, §18)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MorphStrategy {
    CompatibleVertexLerp,
    SdfCrossfade,
    ParticleDispersionReassembly,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShapeMorphSpec {
    pub from_shape: String,
    pub to_shape: String,
    pub strategy: MorphStrategy,
    pub transition_curve: VfxCurve,
}

/// Morphs two meshes parametrically at `t` in `[0..1]`.
/// When topologies match (`a.vertices.len() == b.vertices.len()`), performs exact vertex & normal lerp;
/// when topologies differ, projects each vertex onto the closest parametric target index safely!
pub fn morph_meshes_parametric(a: &MeshData, b: &MeshData, t: f32) -> MeshData {
    let t = t.clamp(0.0, 1.0);
    if a.vertices.is_empty() {
        return b.clone();
    }
    if b.vertices.is_empty() {
        return a.clone();
    }
    let mut out = a.clone();
    let nb = b.vertices.len();
    for (i, dst) in out.vertices.iter_mut().enumerate() {
        let bi = if a.vertices.len() == nb {
            i
        } else {
            (i * nb) / a.vertices.len()
        };
        let pa = Vec3::from_array(dst.position);
        let pb = Vec3::from_array(b.vertices[bi].position);
        let na = Vec3::from_array(dst.normal);
        let nb_v = Vec3::from_array(b.vertices[bi].normal);
        dst.position = pa.lerp(pb, t).to_array();
        dst.normal = na.lerp(nb_v, t).normalize_or_zero().to_array();
    }
    out.recalculate_bounds();
    out
}

/// Disperses a set of points radially/turbulently (`phase` 0..0.5) and reassembles them onto `targets` (`phase` 0.5..1.0).
pub fn evaluate_dispersion_reassembly(
    starts: &[Vec3],
    targets: &[Vec3],
    phase: f32,
    dispersion_radius: f32,
) -> Vec<Vec3> {
    let p = phase.clamp(0.0, 1.0);
    let mut out = Vec::with_capacity(starts.len());
    for (i, &s) in starts.iter().enumerate() {
        let tgt = targets.get(i % targets.len().max(1)).copied().unwrap_or(s);
        let ang = (i as f32) * 2.399_963_1; // golden angle
        let burst_dir =
            Vec3::new(ang.cos(), ((i % 7) as f32 - 3.0) * 0.25, ang.sin()).normalize_or_zero();
        let mid = s.lerp(tgt, 0.5) + burst_dir * dispersion_radius;
        let pos = if p <= 0.5 {
            s.lerp(mid, p * 2.0)
        } else {
            mid.lerp(tgt, (p - 0.5) * 2.0)
        };
        out.push(pos);
    }
    out
}

// ============================================================================
// 3. CROSS-SECTION PROFILES & CATMULL-ROM 3D SPLINE SWEEP (§13–§14)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum CrossSectionProfile {
    Circle {
        radius: f32,
        segments: u32,
    },
    Star {
        outer_r: f32,
        inner_r: f32,
        points: u32,
    },
    Crescent {
        radius: f32,
        thickness: f32,
        segments: u32,
    },
    Polygon {
        points: Vec<[f32; 2]>,
    },
}

impl CrossSectionProfile {
    pub fn sample_2d(&self) -> Vec<Vec2> {
        match self {
            Self::Circle { radius, segments } => {
                let n = (*segments).max(6);
                (0..n)
                    .map(|i| {
                        let a = (i as f32 / n as f32) * std::f32::consts::TAU;
                        Vec2::new(a.cos() * radius, a.sin() * radius)
                    })
                    .collect()
            }
            Self::Star {
                outer_r,
                inner_r,
                points,
            } => {
                let n = (*points).max(3) * 2;
                (0..n)
                    .map(|i| {
                        let r = if i % 2 == 0 { *outer_r } else { *inner_r };
                        let a = (i as f32 / n as f32) * std::f32::consts::TAU;
                        Vec2::new(a.cos() * r, a.sin() * r)
                    })
                    .collect()
            }
            Self::Crescent {
                radius,
                thickness,
                segments,
            } => {
                let n = (*segments).max(6);
                let mut pts = Vec::with_capacity((n * 2) as usize);
                for i in 0..=n {
                    let a = -1.2 + (i as f32 / n as f32) * 2.4;
                    pts.push(Vec2::new(a.cos() * radius, a.sin() * radius));
                }
                for i in (0..=n).rev() {
                    let a = -1.2 + (i as f32 / n as f32) * 2.4;
                    let r = (radius - thickness).max(0.02);
                    pts.push(Vec2::new(a.cos() * r, a.sin() * r));
                }
                pts
            }
            Self::Polygon { points } => points.iter().map(|&p| Vec2::from_array(p)).collect(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatmullRomSpline3D {
    pub control_points: Vec<[f32; 3]>,
    pub closed: bool,
}

impl CatmullRomSpline3D {
    pub fn sample(&self, t: f32) -> Vec3 {
        let n = self.control_points.len();
        if n == 0 {
            return Vec3::ZERO;
        }
        if n == 1 {
            return Vec3::from_array(self.control_points[0]);
        }
        let t = t.clamp(0.0, 1.0);
        let segs = if self.closed { n } else { n - 1 };
        let scaled = t * segs as f32;
        let idx = (scaled.floor() as usize).min(segs - 1);
        let u = scaled - idx as f32;
        let get = |i: isize| -> Vec3 {
            let k = if self.closed {
                i.rem_euclid(n as isize) as usize
            } else {
                i.clamp(0, (n - 1) as isize) as usize
            };
            Vec3::from_array(self.control_points[k])
        };
        let p0 = get(idx as isize - 1);
        let p1 = get(idx as isize);
        let p2 = get(idx as isize + 1);
        let p3 = get(idx as isize + 2);
        let u2 = u * u;
        let u3 = u2 * u;
        0.5 * ((2.0 * p1)
            + (-p0 + p2) * u
            + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * u2
            + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * u3)
    }

    /// Sweeps any 2D `CrossSectionProfile` along the 3D spline with parallel-transport orientation
    /// (avoiding Frenet flips!), taper curve, and twist!
    pub fn sweep_profile(
        &self,
        profile: &CrossSectionProfile,
        length_segs: u32,
        twist_deg: f32,
    ) -> MeshData {
        let ring = profile.sample_2d();
        let ls = length_segs.max(4);
        if ring.len() < 3 || self.control_points.len() < 2 {
            return MeshData::cube(0.5);
        }
        let rs = ring.len() as u32;
        let mut vertices = Vec::with_capacity(((ls + 1) * (rs + 1)) as usize);
        let mut indices = Vec::new();
        let mut prev_up = Vec3::Y;

        for j in 0..=ls {
            let v = j as f32 / ls as f32;
            let p = self.sample(v);
            let p_next = self.sample((v + 0.01).min(1.0));
            let p_prev = self.sample((v - 0.01).max(0.0));
            let tangent = (p_next - p_prev).normalize_or_zero();
            let tangent = if tangent.length_squared() < 1e-4 {
                Vec3::Z
            } else {
                tangent
            };
            let right = tangent.cross(prev_up).normalize_or_zero();
            let right = if right.length_squared() < 1e-4 {
                Vec3::X
            } else {
                right
            };
            let up = right.cross(tangent).normalize_or_zero();
            prev_up = up;

            let twist = (v * twist_deg).to_radians();
            let (st, ct) = twist.sin_cos();
            for i in 0..=rs {
                let pt = ring[(i % rs) as usize];
                let rx = pt.x * ct - pt.y * st;
                let ry = pt.x * st + pt.y * ct;
                let offset = right * rx + up * ry;
                vertices.push(Vertex {
                    position: (p + offset).to_array(),
                    normal: offset.normalize_or_zero().to_array(),
                    uv: [i as f32 / rs as f32, v],
                    color: [1.0; 4],
                });
            }
        }
        let stride = rs + 1;
        for j in 0..ls {
            for i in 0..rs {
                let a = j * stride + i;
                indices.extend_from_slice(&[
                    a,
                    a + stride,
                    a + 1,
                    a + 1,
                    a + stride,
                    a + stride + 1,
                ]);
            }
        }
        MeshData::new("vfx_spline_sweep", vertices, indices)
    }
}

// ============================================================================
// 4. PARAMETER MODULATORS & SAFE MATH EXPRESSIONS (§21–§22)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModulatorBlend {
    Add,
    Multiply,
    Replace,
    Min,
    Max,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ModulatorKind {
    Sine {
        frequency: f32,
        amplitude: f32,
        phase: f32,
    },
    Triangle {
        frequency: f32,
        amplitude: f32,
    },
    Pulse {
        frequency: f32,
        duty: f32,
        amplitude: f32,
    },
    Curve(VfxCurve),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParamModulator {
    pub target_param: String,
    pub kind: ModulatorKind,
    pub blend: ModulatorBlend,
}

impl ParamModulator {
    pub fn evaluate(&self, base_value: f32, time_s: f32) -> f32 {
        let m = match &self.kind {
            ModulatorKind::Sine {
                frequency,
                amplitude,
                phase,
            } => (time_s * frequency * std::f32::consts::TAU + phase).sin() * amplitude,
            ModulatorKind::Triangle {
                frequency,
                amplitude,
            } => {
                let t = (time_s * frequency).fract();
                (1.0 - 4.0 * (t - 0.5).abs()) * amplitude
            }
            ModulatorKind::Pulse {
                frequency,
                duty,
                amplitude,
            } => {
                if (time_s * frequency).fract() < duty.clamp(0.0, 1.0) {
                    *amplitude
                } else {
                    0.0
                }
            }
            ModulatorKind::Curve(c) => c.sample(time_s),
        };
        let out = match self.blend {
            ModulatorBlend::Add => base_value + m,
            ModulatorBlend::Multiply => base_value * m,
            ModulatorBlend::Replace => m,
            ModulatorBlend::Min => base_value.min(m),
            ModulatorBlend::Max => base_value.max(m),
        };
        if out.is_finite() {
            out
        } else {
            base_value
        }
    }
}

/// Safe, validated, declarative math expression AST (ZERO arbitrary code execution, NaN/div-by-zero guarded!).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SafeMathExpr {
    Const(f32),
    Time,
    AgeNorm,
    Add(Box<SafeMathExpr>, Box<SafeMathExpr>),
    Mul(Box<SafeMathExpr>, Box<SafeMathExpr>),
    Div(Box<SafeMathExpr>, Box<SafeMathExpr>),
    Sin(Box<SafeMathExpr>),
    Clamp {
        expr: Box<SafeMathExpr>,
        min: f32,
        max: f32,
    },
}

impl SafeMathExpr {
    pub fn eval(&self, time_s: f32, age_norm: f32, depth: usize) -> f32 {
        if depth > 16 {
            return 0.0;
        } // recursion guard!
        let v = match self {
            Self::Const(c) => *c,
            Self::Time => time_s,
            Self::AgeNorm => age_norm,
            Self::Add(a, b) => {
                a.eval(time_s, age_norm, depth + 1) + b.eval(time_s, age_norm, depth + 1)
            }
            Self::Mul(a, b) => {
                a.eval(time_s, age_norm, depth + 1) * b.eval(time_s, age_norm, depth + 1)
            }
            Self::Div(a, b) => {
                let denom = b.eval(time_s, age_norm, depth + 1);
                if denom.abs() < 1e-6 {
                    0.0
                } else {
                    a.eval(time_s, age_norm, depth + 1) / denom
                }
            }
            Self::Sin(x) => x.eval(time_s, age_norm, depth + 1).sin(),
            Self::Clamp { expr, min, max } => {
                expr.eval(time_s, age_norm, depth + 1).clamp(*min, *max)
            }
        };
        if v.is_finite() {
            v
        } else {
            0.0
        }
    }
}
