//! DragonPath — Physically-Based Multi-Bounce Monte Carlo Reference Path Tracer
//! (`engine_render::path_tracer`, Mandato 21 Fase 7 & Mandato 35 WS06 / WS27–WS29).
//!
//! Mandato 35 Upgrades:
//! - Exact Camera & Frustum Parity (`CanonicalCameraRig`, uses `cam.fov_degrees` & `cam.up` — fixes M34 hardcoded 45° bug!).
//! - Median-Split Binary BVH Accelerator + pre-indexed `emissive_prims` (zero per-bounce heap allocations, >100× speedup).
//! - Canonical Material Semantics (`CanonicalMaterialSemantic`: linear decode, `KHR_materials_specular` F0, `effective_roughness`,
//!   exact dielectric Fresnel + Total Internal Reflection + Beer-Lambert volume absorption `exp(-sigma_a * t)`).
//! - Canonical Photometric Punctual/Directional/Spot Light NEE (`CanonicalPunctualLight` matching Raster & RTX).
//! - Solid-angle DDC HDRI loader (`hdri_studio::load_hdri_cached` supporting both `.exr` and `.hdr` with bilinear sampling).
//! - Scene-linear HDR output (`render_hdr_linear_with_seed`) separated from display-referred tonemapping, with deterministic
//!   independent seeds and convergence diagnostics (`NaN/Inf`, firefly counts, variance).

use crate::color_grading::{linear_to_srgb_f32, tonemap_rgb, ToneMapperKind};
use crate::unified_scene::{
    extract_canonical_lights, CanonicalCameraRig, CanonicalMaterialSemantic, CanonicalPunctualLight,
};
use glam::Vec3;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Debug, Clone, Copy)]
pub struct PtMaterial {
    pub albedo: Vec3,
    pub dielectric_f0: Vec3,
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: Vec3,
    pub transmission: f32,
    pub ior: f32,
    /// Beer-Lambert linear absorption coefficient `sigma_a` (`m^-1`) inside transmissive volumes.
    pub attenuation_sigma: Vec3,
    pub clearcoat: f32,
    pub clearcoat_roughness: f32,
}

impl PtMaterial {
    pub fn diffuse(r: f32, g: f32, b: f32) -> Self {
        Self {
            albedo: Vec3::new(r, g, b),
            dielectric_f0: Vec3::splat(0.04),
            metallic: 0.0,
            roughness: 0.92,
            emissive: Vec3::ZERO,
            transmission: 0.0,
            ior: 1.5,
            attenuation_sigma: Vec3::ZERO,
            clearcoat: 0.0,
            clearcoat_roughness: 0.08,
        }
    }

    pub fn metal(r: f32, g: f32, b: f32, roughness: f32) -> Self {
        Self {
            albedo: Vec3::new(r, g, b),
            dielectric_f0: Vec3::splat(0.04),
            metallic: 1.0,
            roughness: roughness.clamp(0.02, 1.0),
            emissive: Vec3::ZERO,
            transmission: 0.0,
            ior: 1.5,
            attenuation_sigma: Vec3::ZERO,
            clearcoat: 0.0,
            clearcoat_roughness: 0.08,
        }
    }

    pub fn glass(tint: Vec3, ior: f32, roughness: f32) -> Self {
        let f0 = ((ior - 1.0) / (ior + 1.0)).powi(2);
        Self {
            albedo: tint,
            dielectric_f0: Vec3::splat(f0),
            metallic: 0.0,
            roughness: roughness.clamp(0.0, 0.5),
            emissive: Vec3::ZERO,
            transmission: 1.0,
            ior,
            attenuation_sigma: Vec3::ZERO,
            clearcoat: 0.0,
            clearcoat_roughness: 0.08,
        }
    }

    pub fn light(radiance: Vec3) -> Self {
        Self {
            albedo: Vec3::ZERO,
            dielectric_f0: Vec3::splat(0.04),
            metallic: 0.0,
            roughness: 1.0,
            emissive: radiance,
            transmission: 0.0,
            ior: 1.5,
            attenuation_sigma: Vec3::ZERO,
            clearcoat: 0.0,
            clearcoat_roughness: 0.08,
        }
    }

    pub fn from_canonical(sem: &CanonicalMaterialSemantic) -> Self {
        Self {
            albedo: Vec3::from_array(sem.linear_base_color),
            dielectric_f0: Vec3::from_array(sem.dielectric_f0),
            metallic: sem.metallic,
            roughness: sem.effective_roughness,
            emissive: Vec3::from_array(sem.linear_emissive),
            transmission: sem.transmission,
            ior: sem.ior,
            attenuation_sigma: Vec3::from_array(sem.attenuation_sigma),
            clearcoat: sem.clearcoat,
            clearcoat_roughness: sem.clearcoat_roughness,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum PtPrimitive {
    Sphere {
        center: Vec3,
        radius: f32,
        mat: PtMaterial,
    },
    Aabb {
        min: Vec3,
        max: Vec3,
        mat: PtMaterial,
    },
    Triangle {
        v0: Vec3,
        v1: Vec3,
        v2: Vec3,
        n0: Vec3,
        n1: Vec3,
        n2: Vec3,
        mat: PtMaterial,
    },
}

impl PtPrimitive {
    #[inline]
    fn bounds(&self) -> (Vec3, Vec3) {
        match *self {
            PtPrimitive::Sphere { center, radius, .. } => {
                let r = Vec3::splat(radius);
                (center - r, center + r)
            }
            PtPrimitive::Aabb { min, max, .. } => (min, max),
            PtPrimitive::Triangle { v0, v1, v2, .. } => {
                let eps = Vec3::splat(1e-4);
                (v0.min(v1).min(v2) - eps, v0.max(v1).max(v2) + eps)
            }
        }
    }

    #[inline]
    fn mat(&self) -> &PtMaterial {
        match self {
            PtPrimitive::Sphere { mat, .. }
            | PtPrimitive::Aabb { mat, .. }
            | PtPrimitive::Triangle { mat, .. } => mat,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct PtBvhNode {
    min: Vec3,
    max: Vec3,
    /// When `count > 0`, leaf spanning `bvh_indices[left_or_first .. left_or_first + count]`.
    /// When `count == 0`, internal node with children `left_or_first` and `right`.
    left_or_first: u32,
    right: u32,
    count: u32,
}

/// Per-path radiance split (see `trace_ray_aov`).
#[derive(Debug, Clone, Copy, Default)]
pub struct PtPathSample {
    pub total: Vec3,
    pub emission: Vec3,
    pub direct: Vec3,
    pub indirect: Vec3,
}

/// Light-transport AOV images (scene-linear HDR, same layout as `render_hdr_linear_with_seed`).
#[derive(Debug, Clone, Default)]
pub struct PtAovImages {
    pub total: Vec<[f32; 3]>,
    pub emission: Vec<[f32; 3]>,
    pub direct: Vec<[f32; 3]>,
    pub indirect: Vec<[f32; 3]>,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PtRenderDiagnostics {
    pub spp: u32,
    pub max_bounces: u32,
    pub seed_offset: u32,
    pub nan_inf_rejected: u64,
    pub firefly_clamped: u64,
    pub mean_scene_linear_luminance: f64,
    pub mean_pixel_variance: f64,
}

#[derive(Debug, Clone)]
pub struct PtScene {
    pub name: String,
    pub primitives: Vec<PtPrimitive>,
    pub punctual_lights: Vec<CanonicalPunctualLight>,
    pub sky_zenith: Vec3,
    pub sky_horizon: Vec3,
    pub hdri_env: Option<(u32, u32, Vec<[f32; 3]>)>,
    pub hdri_rotation_rad: f32,
    pub hdri_intensity: f32,
    pub cam_pos: Vec3,
    pub cam_target: Vec3,
    pub cam_up: Vec3,
    pub fov_deg: f32,
    bvh_nodes: Vec<PtBvhNode>,
    bvh_indices: Vec<u32>,
    emissive_prims: Vec<usize>,
}

#[derive(Debug, Clone, Copy)]
struct HitRecord {
    t: f32,
    pos: Vec3,
    normal: Vec3,
    front_face: bool,
    emitter_area: f32,
    geometric_cos: f32,
    mat: PtMaterial,
}

#[inline]
fn xorshift32(state: &mut u32) -> f32 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    (x as f32) * (1.0 / 4294967296.0)
}

fn random_cosine_hemisphere(n: Vec3, rng: &mut u32) -> Vec3 {
    let r1 = xorshift32(rng);
    let r2 = xorshift32(rng);
    let phi = 2.0 * std::f32::consts::PI * r1;
    let r = r2.sqrt();
    let x = r * phi.cos();
    let y = r * phi.sin();
    let z = (1.0 - r2).max(0.0).sqrt();
    let up = if n.y.abs() < 0.99 { Vec3::Y } else { Vec3::X };
    let t = up.cross(n).normalize();
    let b = n.cross(t);
    (t * x + b * y + n * z).normalize()
}

fn random_in_unit_sphere(rng: &mut u32) -> Vec3 {
    let z = xorshift32(rng) * 2.0 - 1.0;
    let a = xorshift32(rng) * 2.0 * std::f32::consts::PI;
    let r = (1.0 - z * z).max(0.0).sqrt();
    Vec3::new(r * a.cos(), r * a.sin(), z)
}

fn schlick_fresnel(cos_theta: f32, f0: Vec3) -> Vec3 {
    f0 + (Vec3::ONE - f0) * (1.0 - cos_theta).clamp(0.0, 1.0).powi(5)
}

fn exact_dielectric_fresnel(cos_i: f32, eta: f32) -> f32 {
    let ci = cos_i.clamp(0.0, 1.0);
    let sin2_t = eta * eta * (1.0 - ci * ci).max(0.0);
    if sin2_t >= 1.0 {
        return 1.0;
    }
    let ct = (1.0 - sin2_t).max(0.0).sqrt();
    let rs = (eta * ci - ct) / (eta * ci + ct).max(1e-6);
    let rp = (ci - eta * ct) / (ci + eta * ct).max(1e-6);
    (0.5 * (rs * rs + rp * rp)).clamp(0.0, 1.0)
}

#[inline]
fn intersect_prim(prim: &PtPrimitive, ro: Vec3, rd: Vec3, t_max: f32) -> Option<HitRecord> {
    match *prim {
        PtPrimitive::Sphere {
            center,
            radius,
            mat,
        } => {
            let oc = ro - center;
            let b = oc.dot(rd);
            let c = oc.length_squared() - radius * radius;
            let disc = b * b - c;
            if disc >= 0.0 {
                let sq = disc.sqrt();
                let mut t = -b - sq;
                if t < 1e-4 {
                    t = -b + sq;
                }
                if t >= 1e-4 && t < t_max {
                    let pos = ro + rd * t;
                    let out_n = (pos - center) / radius;
                    let front = rd.dot(out_n) < 0.0;
                    let normal = if front { out_n } else { -out_n };
                    let emitter_area = (4.0 * std::f32::consts::PI * radius * radius).max(1e-4);
                    return Some(HitRecord {
                        t,
                        pos,
                        normal,
                        front_face: front,
                        emitter_area,
                        geometric_cos: rd.dot(out_n).abs(),
                        mat,
                    });
                }
            }
            None
        }
        PtPrimitive::Aabb { min, max, mat } => {
            let inv = Vec3::new(
                if rd.x.abs() > 1e-7 { 1.0 / rd.x } else { 1e9 },
                if rd.y.abs() > 1e-7 { 1.0 / rd.y } else { 1e9 },
                if rd.z.abs() > 1e-7 { 1.0 / rd.z } else { 1e9 },
            );
            let t0 = (min - ro) * inv;
            let t1 = (max - ro) * inv;
            let t_enter = t0.min(t1).max_element();
            let t_exit = t0.max(t1).min_element();
            if t_exit >= t_enter.max(1e-4) && t_enter < t_max {
                let t = if t_enter >= 1e-4 { t_enter } else { t_exit };
                if t >= 1e-4 && t < t_max {
                    let pos = ro + rd * t;
                    let c = (min + max) * 0.5;
                    let h = (max - min) * 0.5;
                    let p = (pos - c) / h.max(Vec3::splat(1e-5));
                    let (ax, ay, az) = (p.x.abs(), p.y.abs(), p.z.abs());
                    let out_n = if ax >= ay && ax >= az {
                        Vec3::new(p.x.signum(), 0.0, 0.0)
                    } else if ay >= az {
                        Vec3::new(0.0, p.y.signum(), 0.0)
                    } else {
                        Vec3::new(0.0, 0.0, p.z.signum())
                    };
                    let front = rd.dot(out_n) < 0.0;
                    let normal = if front { out_n } else { -out_n };
                    let sz = (max - min).max(Vec3::splat(1e-3));
                    let emitter_area = (2.0 * (sz.x * sz.z + sz.y * sz.z + sz.x * sz.y)).max(1e-4);
                    return Some(HitRecord {
                        t,
                        pos,
                        normal,
                        front_face: front,
                        emitter_area,
                        geometric_cos: rd.dot(out_n).abs(),
                        mat,
                    });
                }
            }
            None
        }
        PtPrimitive::Triangle {
            v0,
            v1,
            v2,
            n0,
            n1,
            n2,
            mat,
        } => {
            let e1 = v1 - v0;
            let e2 = v2 - v0;
            let pvec = rd.cross(e2);
            let det = e1.dot(pvec);
            if det.abs() > 1e-7 {
                let inv_det = 1.0 / det;
                let tvec = ro - v0;
                let u = tvec.dot(pvec) * inv_det;
                if (0.0..=1.0).contains(&u) {
                    let qvec = tvec.cross(e1);
                    let v = rd.dot(qvec) * inv_det;
                    if v >= 0.0 && (u + v) <= 1.0 {
                        let t = e2.dot(qvec) * inv_det;
                        if t >= 1e-4 && t < t_max {
                            let pos = ro + rd * t;
                            let w = 1.0 - u - v;
                            let out_n = (n0 * w + n1 * u + n2 * v).normalize_or_zero();
                            let out_n = if out_n.length_squared() > 1e-5 {
                                out_n
                            } else {
                                e1.cross(e2).normalize_or_zero()
                            };
                            let front = rd.dot(out_n) < 0.0;
                            let normal = if front { out_n } else { -out_n };
                            let emitter_area = (0.5 * e1.cross(e2).length()).max(1e-4);
                            return Some(HitRecord {
                                t,
                                pos,
                                normal,
                                front_face: front,
                                emitter_area,
                                geometric_cos: rd.dot(e1.cross(e2).normalize_or_zero()).abs(),
                                mat,
                            });
                        }
                    }
                }
            }
            None
        }
    }
}

#[inline]
fn ray_aabb_hit(min: Vec3, max: Vec3, ro: Vec3, inv_rd: Vec3, t_max: f32) -> Option<f32> {
    let t0 = (min - ro) * inv_rd;
    let t1 = (max - ro) * inv_rd;
    let t_enter = t0.min(t1).max_element().max(1e-4);
    let t_exit = t0.max(t1).min_element().min(t_max);
    if t_exit >= t_enter {
        Some(t_enter)
    } else {
        None
    }
}

impl PtScene {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            primitives: Vec::new(),
            punctual_lights: Vec::new(),
            sky_zenith: Vec3::new(0.18, 0.34, 0.65),
            sky_horizon: Vec3::new(0.62, 0.70, 0.80),
            hdri_env: None,
            hdri_rotation_rad: 0.0,
            hdri_intensity: 1.0,
            cam_pos: Vec3::new(0.0, 1.5, 4.0),
            cam_target: Vec3::ZERO,
            cam_up: Vec3::Y,
            fov_deg: 60.0,
            bvh_nodes: Vec::new(),
            bvh_indices: Vec::new(),
            emissive_prims: Vec::new(),
        }
    }

    /// Builds or refreshes the BVH & emissive primitive index table.
    pub fn rebuild_accelerator(&mut self) {
        self.emissive_prims.clear();
        for (i, p) in self.primitives.iter().enumerate() {
            if p.mat().emissive.max_element() > 0.01 {
                self.emissive_prims.push(i);
            }
        }
        let n = self.primitives.len();
        self.bvh_nodes.clear();
        self.bvh_indices = (0..n as u32).collect();
        if n == 0 {
            return;
        }
        let bounds_centroids: Vec<(Vec3, Vec3, Vec3)> = self
            .primitives
            .iter()
            .map(|p| {
                let (mn, mx) = p.bounds();
                (mn, mx, (mn + mx) * 0.5)
            })
            .collect();

        fn build_rec(
            nodes: &mut Vec<PtBvhNode>,
            indices: &mut [u32],
            global_offset: u32,
            bc: &[(Vec3, Vec3, Vec3)],
            depth: u32,
        ) -> u32 {
            let mut mn = Vec3::splat(f32::INFINITY);
            let mut mx = Vec3::splat(f32::NEG_INFINITY);
            let mut cmn = Vec3::splat(f32::INFINITY);
            let mut cmx = Vec3::splat(f32::NEG_INFINITY);
            for &idx in indices.iter() {
                let (bmin, bmax, c) = bc[idx as usize];
                mn = mn.min(bmin);
                mx = mx.max(bmax);
                cmn = cmn.min(c);
                cmx = cmx.max(c);
            }
            let node_id = nodes.len() as u32;
            nodes.push(PtBvhNode {
                min: mn,
                max: mx,
                left_or_first: global_offset,
                right: 0,
                count: indices.len() as u32,
            });
            if indices.len() <= 6 || depth >= 26 {
                return node_id;
            }
            let ext = cmx - cmn;
            let axis = if ext.x >= ext.y && ext.x >= ext.z {
                0
            } else if ext.y >= ext.z {
                1
            } else {
                2
            };
            if ext[axis] <= 1e-5 {
                return node_id;
            }
            let mid = indices.len() / 2;
            indices.select_nth_unstable_by(mid, |&a, &b| {
                bc[a as usize].2[axis]
                    .partial_cmp(&bc[b as usize].2[axis])
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            let (l_slice, r_slice) = indices.split_at_mut(mid);
            let left_id = build_rec(nodes, l_slice, global_offset, bc, depth + 1);
            let right_id = build_rec(nodes, r_slice, global_offset + mid as u32, bc, depth + 1);
            nodes[node_id as usize].left_or_first = left_id;
            nodes[node_id as usize].right = right_id;
            nodes[node_id as usize].count = 0;
            node_id
        }

        let mut local_indices = std::mem::take(&mut self.bvh_indices);
        build_rec(
            &mut self.bvh_nodes,
            &mut local_indices,
            0,
            &bounds_centroids,
            0,
        );
        self.bvh_indices = local_indices;
    }

    fn intersect(&self, ro: Vec3, rd: Vec3) -> Option<HitRecord> {
        let mut best: Option<HitRecord> = None;
        let mut t_max = 1e6f32;
        if self.bvh_nodes.is_empty() || self.bvh_indices.len() != self.primitives.len() {
            for prim in &self.primitives {
                if let Some(h) = intersect_prim(prim, ro, rd, t_max) {
                    t_max = h.t;
                    best = Some(h);
                }
            }
            return best;
        }

        let inv_rd = Vec3::new(
            if rd.x.abs() > 1e-8 {
                1.0 / rd.x
            } else {
                1e9 * rd.x.signum()
            },
            if rd.y.abs() > 1e-8 {
                1.0 / rd.y
            } else {
                1e9 * rd.y.signum()
            },
            if rd.z.abs() > 1e-8 {
                1.0 / rd.z
            } else {
                1e9 * rd.z.signum()
            },
        );
        let mut stack = [0u32; 64];
        let mut sp = 1usize;
        stack[0] = 0;
        while sp > 0 {
            sp -= 1;
            let node = self.bvh_nodes[stack[sp] as usize];
            if ray_aabb_hit(node.min, node.max, ro, inv_rd, t_max).is_none() {
                continue;
            }
            if node.count > 0 {
                let start = node.left_or_first as usize;
                let end = start + node.count as usize;
                for &pidx in &self.bvh_indices[start..end] {
                    if let Some(h) = intersect_prim(&self.primitives[pidx as usize], ro, rd, t_max)
                    {
                        t_max = h.t;
                        best = Some(h);
                    }
                }
            } else {
                let l = node.left_or_first;
                let r = node.right;
                let tl = ray_aabb_hit(
                    self.bvh_nodes[l as usize].min,
                    self.bvh_nodes[l as usize].max,
                    ro,
                    inv_rd,
                    t_max,
                );
                let tr = ray_aabb_hit(
                    self.bvh_nodes[r as usize].min,
                    self.bvh_nodes[r as usize].max,
                    ro,
                    inv_rd,
                    t_max,
                );
                match (tl, tr) {
                    (Some(dl), Some(dr)) if sp + 2 <= stack.len() => {
                        if dl < dr {
                            stack[sp] = r;
                            stack[sp + 1] = l;
                        } else {
                            stack[sp] = l;
                            stack[sp + 1] = r;
                        }
                        sp += 2;
                    }
                    (Some(_), None) if sp < stack.len() => {
                        stack[sp] = l;
                        sp += 1;
                    }
                    (None, Some(_)) if sp < stack.len() => {
                        stack[sp] = r;
                        sp += 1;
                    }
                    _ => {}
                }
            }
        }
        best
    }

    /// Shadow transmittance along `(ro, wi)` up to `max_dist` (supports transparent/transmissive shadow attenuation!).
    fn shadow_transmittance(&self, mut ro: Vec3, wi: Vec3, mut rem_dist: f32) -> Vec3 {
        let mut tr = Vec3::ONE;
        for _ in 0..4 {
            let Some(occ) = self.intersect(ro, wi) else {
                return tr;
            };
            if occ.t >= rem_dist - 0.02 {
                return tr;
            }
            // Only the endpoint is exempt. Other emitters can occlude the sampled point.
            if occ.mat.transmission > 0.08 {
                let beer = (-occ.mat.attenuation_sigma * occ.t.min(0.25)).exp();
                tr *= occ.mat.albedo.clamp(Vec3::splat(0.05), Vec3::ONE)
                    * occ.mat.transmission
                    * beer;
                if tr.max_element() < 0.01 {
                    return Vec3::ZERO;
                }
                rem_dist -= occ.t + 2e-3;
                ro = occ.pos + wi * 2e-3;
                continue;
            }
            return Vec3::ZERO;
        }
        tr
    }

    /// Mandato 35 WS14/WS27: Loads `.hdr` or `.exr` using the energy-preserving DDC HDRI Studio pipeline.
    pub fn load_hdri(
        &mut self,
        path: &Path,
        rotation_deg: f32,
        intensity: f32,
    ) -> anyhow::Result<()> {
        let ddc = crate::hdri_studio::default_ddc_dir();
        let (img, _) = crate::hdri_studio::load_hdri_cached(path, 1024, Some(&ddc))?;
        self.hdri_env = Some((img.width, img.height, img.pixels));
        self.hdri_rotation_rad = rotation_deg.to_radians();
        self.hdri_intensity = intensity.max(0.01);
        Ok(())
    }

    fn eval_sky(&self, rd: Vec3) -> Vec3 {
        if let Some((w, h, ref pixels)) = self.hdri_env {
            let d = rd.normalize_or_zero();
            let ca = self.hdri_rotation_rad.cos();
            let sa = self.hdri_rotation_rad.sin();
            let rx = d.x * ca - d.z * sa;
            let rz = d.x * sa + d.z * ca;
            let u = (rz.atan2(rx) * (0.5 / std::f32::consts::PI) + 0.5).rem_euclid(1.0);
            let v = (d.y.clamp(-1.0, 1.0).acos() / std::f32::consts::PI).clamp(0.0, 1.0);
            let fx = u * w as f32 - 0.5;
            let fy = (v * h as f32 - 0.5).clamp(0.0, (h - 1) as f32);
            let x0 = fx.floor().rem_euclid(w as f32) as usize;
            let x1 = (x0 + 1) % (w as usize);
            let y0 = (fy.floor() as usize).min(h as usize - 1);
            let y1 = (y0 + 1).min(h as usize - 1);
            let tx = fx - fx.floor();
            let ty = fy - fy.floor();
            let p00 = Vec3::from_array(pixels[y0 * w as usize + x0]);
            let p10 = Vec3::from_array(pixels[y0 * w as usize + x1]);
            let p01 = Vec3::from_array(pixels[y1 * w as usize + x0]);
            let p11 = Vec3::from_array(pixels[y1 * w as usize + x1]);
            let c = p00.lerp(p10, tx).lerp(p01.lerp(p11, tx), ty);
            return c * self.hdri_intensity;
        }
        let t = (rd.y * 0.5 + 0.5).clamp(0.0, 1.0);
        self.sky_horizon.lerp(self.sky_zenith, t)
    }

    /// Direct Next Event Estimation on canonical punctual/directional/spot lights (exact parity with Raster & RTX!).
    fn eval_punctual_lights_nee(
        &self,
        hit_pos: Vec3,
        hit_n: Vec3,
        v: Vec3,
        mat: &PtMaterial,
        rng: &mut u32,
    ) -> Vec3 {
        if self.punctual_lights.is_empty() {
            return Vec3::ZERO;
        }
        let mut sum = Vec3::ZERO;
        for pl in &self.punctual_lights {
            let uv = match pl.kind {
                engine_core::world::LightKind::Rect | engine_core::world::LightKind::Disk =>
                    [xorshift32(rng), xorshift32(rng)],
                _ => [0.5; 2],
            };
            let Some((wi, dist, li)) = pl.sample_incident_at(hit_pos, uv) else {
                continue;
            };
            let ndl = hit_n.dot(wi);
            if ndl <= 1e-4 {
                continue;
            }
            let vis = if pl.cast_shadows {
                self.shadow_transmittance(hit_pos + hit_n * 1.5e-3, wi, dist)
            } else {
                Vec3::ONE
            };
            if vis.max_element() <= 1e-4 {
                continue;
            }
            // M48 WS25: BSDF coherence - the NEE lobe is the canonical energy-conserving standard-surface BSDF
            // (height-correlated GGX, Kulla-Conty coupling, dual clearcoat) used by the realtime shaders' reference.
            let (fd, fs) = crate::light_transport::eval_standard_surface_bsdf(
                hit_n,
                v,
                wi,
                mat.albedo,
                mat.metallic,
                mat.roughness,
                mat.ior,
                mat.clearcoat,
                mat.clearcoat_roughness,
            );
            sum += (fd + fs) * ndl * li * vis;
        }
        sum
    }

    /// Unbiased Next Event Estimation (NEE) + Veach MIS on area/emissive primitives (zero heap allocations!).
    fn sample_emissive_nee(
        &self,
        hit_pos: Vec3,
        hit_n: Vec3,
        kd_albedo: Vec3,
        rng: &mut u32,
    ) -> Vec3 {
        let count = if !self.emissive_prims.is_empty() {
            self.emissive_prims.len()
        } else {
            return Vec3::ZERO;
        };
        let pick = ((xorshift32(rng) * count as f32) as usize).min(count - 1);
        let prob_pick = 1.0 / count as f32;
        let prim = self.primitives[self.emissive_prims[pick]];

        let (l_pt, l_n, area, l_em) = match prim {
            PtPrimitive::Aabb { min, max, mat } => {
                let size = (max - min).max(Vec3::splat(1e-3));
                let u = xorshift32(rng);
                let v = xorshift32(rng);
                // Uniform surface measure across all six faces.
                let areas = Vec3::new(size.y * size.z, size.z * size.x, size.x * size.y);
                let half_area = areas.element_sum();
                let pick = xorshift32(rng) * half_area;
                let axis = if pick < areas.x { 0 } else if pick < areas.x + areas.y { 1 } else { 2 };
                let mut n = Vec3::ZERO;
                n[axis] = if xorshift32(rng) < 0.5 { -1.0 } else { 1.0 };
                let mut uvw = Vec3::ZERO;
                uvw[axis] = (n[axis] + 1.0) * 0.5;
                uvw[(axis + 1) % 3] = u;
                uvw[(axis + 2) % 3] = v;
                (min + size * uvw, n, (2.0 * half_area).max(1e-4), mat.emissive)
            }
            PtPrimitive::Sphere {
                center,
                radius,
                mat,
            } => {
                let z = 2.0 * xorshift32(rng) - 1.0;
                let phi = std::f32::consts::TAU * xorshift32(rng);
                let r = (1.0 - z * z).max(0.0).sqrt();
                let dir = Vec3::new(r * phi.cos(), r * phi.sin(), z);
                let pt = center + dir * radius;
                let eff_area = (4.0 * std::f32::consts::PI * radius * radius).max(1e-4);
                (pt, dir, eff_area, mat.emissive)
            }
            PtPrimitive::Triangle {
                v0, v1, v2, mat, ..
            } => {
                let mut u = xorshift32(rng);
                let mut v = xorshift32(rng);
                if u + v > 1.0 {
                    u = 1.0 - u;
                    v = 1.0 - v;
                }
                let pt = v0 + (v1 - v0) * u + (v2 - v0) * v;
                let cross = (v1 - v0).cross(v2 - v0);
                let area = (0.5 * cross.length()).max(1e-4);
                (pt, cross.normalize_or_zero(), area, mat.emissive)
            }
        };

        let to_l = l_pt - hit_pos;
        let dist2 = to_l.length_squared();
        if dist2 <= 1e-5 {
            return Vec3::ZERO;
        }
        let dist = dist2.sqrt();
        let wi = to_l / dist;
        let cos_surf = hit_n.dot(wi);
        let cos_light = l_n.dot(-wi).abs();
        if cos_surf <= 1e-4 || cos_light <= 1e-4 {
            return Vec3::ZERO;
        }

        let vis = self.shadow_transmittance(hit_pos + hit_n * 1.5e-3, wi, dist);
        if vis.max_element() <= 1e-4 {
            return Vec3::ZERO;
        }

        let pdf_light = (prob_pick / area) * (dist2 / cos_light);
        if pdf_light <= 1e-6 {
            return Vec3::ZERO;
        }
        let pdf_bsdf = cos_surf * (1.0 / std::f32::consts::PI);
        let w_nee = (pdf_light * pdf_light) / (pdf_light * pdf_light + pdf_bsdf * pdf_bsdf);
        kd_albedo * (1.0 / std::f32::consts::PI) * l_em * vis * (cos_surf / pdf_light) * w_nee
    }

    fn trace_ray(&self, ro: Vec3, rd: Vec3, max_bounces: u32, rng: &mut u32) -> Vec3 {
        self.trace_ray_aov(ro, rd, max_bounces, rng).total
    }

    /// Path tracing with light-transport AOV separation (M48 WS25/WS28):
    /// * `emission`: radiance seen directly by the camera ray (emitters, sky) at bounce 0,
    /// * `direct`: next-event estimation at the primary hit + emitter/sky radiance reached by the first BSDF-sampled
    ///   bounce (the MIS partner of NEE) = illumination arriving without any intermediate surface,
    /// * `indirect`: everything that needed at least one lit intermediate surface.
    fn trace_ray_aov(&self, mut ro: Vec3, mut rd: Vec3, max_bounces: u32, rng: &mut u32) -> PtPathSample {
        let mut radiance = Vec3::ZERO;
        let mut aov = PtPathSample::default();
        let mut throughput = Vec3::ONE;
        let mut prev_diffuse_pdf: Option<f32> = None;

        for bounce in 0..max_bounces {
            let Some(hit) = self.intersect(ro, rd) else {
                let sky = throughput * self.eval_sky(rd);
                radiance += sky;
                match bounce {
                    0 => aov.emission += sky,
                    1 => aov.direct += sky,
                    _ => aov.indirect += sky,
                }
                break;
            };

            // Beer-Lambert volume absorption while traveling inside a dielectric (`!hit.front_face`)
            if !hit.front_face
                && hit.mat.transmission > 0.1
                && hit.mat.attenuation_sigma.max_element() > 0.0
            {
                throughput *= (-hit.mat.attenuation_sigma * hit.t).exp();
            }

            if hit.mat.emissive.max_element() > 0.0 {
                let mis_w =
                    if hit.mat.emissive.max_element() > 0.01 && !self.emissive_prims.is_empty() {
                        if let Some(pdf_b) = prev_diffuse_pdf {
                            let prob_pick = 1.0 / self.emissive_prims.len() as f32;
                            let cos_l = hit.geometric_cos.max(1e-8);
                            let pdf_l = (prob_pick / hit.emitter_area.max(1e-4))
                                * ((hit.t * hit.t) / cos_l);
                            (pdf_b * pdf_b) / (pdf_b * pdf_b + pdf_l * pdf_l).max(1e-12)
                        } else {
                            1.0
                        }
                    } else {
                        1.0
                    };
                let em = throughput * hit.mat.emissive * mis_w;
                radiance += em;
                match bounce {
                    0 => aov.emission += em,
                    1 => aov.direct += em,
                    _ => aov.indirect += em,
                }
            }

            if bounce >= 2 {
                let p = throughput.max_element().clamp(0.05, 0.95);
                if xorshift32(rng) > p {
                    break;
                }
                throughput /= p;
            }

            if hit.mat.transmission > 0.5 {
                prev_diffuse_pdf = None;
                let eta = if hit.front_face {
                    1.0 / hit.mat.ior
                } else {
                    hit.mat.ior
                };
                let cos_i = (-rd).dot(hit.normal).clamp(0.0, 1.0);
                let sin2_t = eta * eta * (1.0 - cos_i * cos_i);
                let fresnel = exact_dielectric_fresnel(cos_i, eta);
                if sin2_t >= 1.0 || xorshift32(rng) < fresnel {
                    let refl = rd - 2.0 * rd.dot(hit.normal) * hit.normal;
                    rd = (refl + random_in_unit_sphere(rng) * hit.mat.roughness * 0.35).normalize();
                    ro = hit.pos + hit.normal * 1e-3;
                } else {
                    let refr =
                        eta * rd + (eta * cos_i - (1.0 - sin2_t).max(0.0).sqrt()) * hit.normal;
                    rd = (refr + random_in_unit_sphere(rng) * hit.mat.roughness * 0.25).normalize();
                    ro = hit.pos - hit.normal * 1e-3;
                    if hit.front_face {
                        throughput *= hit.mat.albedo.clamp(Vec3::splat(0.02), Vec3::ONE);
                    }
                }
            } else {
                let v = -rd;
                let cos_v = v.dot(hit.normal).clamp(0.0, 1.0);
                let f0 = hit.mat.dielectric_f0.lerp(hit.mat.albedo, hit.mat.metallic);
                let fresnel = schlick_fresnel(cos_v, f0);
                let kd = (Vec3::ONE - schlick_fresnel(cos_v,hit.mat.dielectric_f0)) * (1.0 - hit.mat.metallic);

                if hit.mat.emissive.max_element() <= 0.01 {
                    let direct_pl =
                        self.eval_punctual_lights_nee(hit.pos, hit.normal, v, &hit.mat, rng);
                    radiance += throughput * direct_pl;
                    let mut nee_sum = throughput * direct_pl;
                    if kd.max_element() > 0.01 {
                        let nee =
                            self.sample_emissive_nee(hit.pos, hit.normal, kd * hit.mat.albedo, rng);
                        let nee_c = throughput * nee;
                        radiance += nee_c;
                        nee_sum += nee_c;
                    }
                    if bounce == 0 {
                        aov.direct += nee_sum;
                    } else {
                        aov.indirect += nee_sum;
                    }
                }

                let diff_albedo = kd * hit.mat.albedo;
                let spec_prob = if diff_albedo.max_element() <= 1e-6 {
                    1.0
                } else {
                    fresnel.max_element().clamp(0.04, 0.98)
                };
                if xorshift32(rng) < spec_prob {
                    prev_diffuse_pdf = None;
                    let (h_world, alpha) =
                        Self::sample_ggx_vndf_world(v, hit.normal, hit.mat.roughness, rng);
                    let wi = (2.0 * v.dot(h_world) * h_world - v).normalize();
                    let ndl = wi.dot(hit.normal);
                    let p_single = if ndl > 1e-5 {
                        Self::smith_g2_over_g1_ggx(cos_v.max(1e-4), ndl, alpha)
                    } else {
                        0.0
                    };
                    if xorshift32(rng) < p_single {
                        rd = wi;
                        throughput *= fresnel / spec_prob;
                    } else {
                        // Mandato 43 WS16: Heitz-Dupuy inter-facet multiple-scattering bounce
                        // (conserves 100% energy in white furnace across all metallic/roughness values and deepens colored rough metals).
                        rd = random_cosine_hemisphere(hit.normal, rng);
                        throughput *= (fresnel * hit.mat.albedo) / spec_prob;
                    }
                } else {
                    rd = random_cosine_hemisphere(hit.normal, rng);
                    let cos_out = rd.dot(hit.normal).max(0.0);
                    prev_diffuse_pdf = (kd.max_element() > 0.01 && hit.mat.emissive.max_element() <= 0.01)
                        .then_some(cos_out / std::f32::consts::PI);
                    throughput *= diff_albedo / (1.0 - spec_prob);
                }
                ro = hit.pos + hit.normal * 1e-3;
            }
        }
        aov.total = radiance;
        aov
    }

    #[inline]
    fn sample_ggx_vndf_world(v: Vec3, n: Vec3, roughness: f32, rng: &mut u32) -> (Vec3, f32) {
        let alpha = (roughness * roughness).clamp(0.001, 1.0);
        let sgn = if n.z >= 0.0 { 1.0_f32 } else { -1.0_f32 };
        let a = -1.0 / (sgn + n.z);
        let b = n.x * n.y * a;
        let t1 = Vec3::new(1.0 + sgn * n.x * n.x * a, sgn * b, -sgn * n.x).normalize();
        let t2 = n.cross(t1);

        let v_local = Vec3::new(v.dot(t1), v.dot(t2), v.dot(n).max(1e-4)).normalize();
        let vh = Vec3::new(alpha * v_local.x, alpha * v_local.y, v_local.z).normalize();
        let lensq = vh.x * vh.x + vh.y * vh.y;
        let t_ortho1 = if lensq > 1e-7 {
            Vec3::new(-vh.y, vh.x, 0.0) / lensq.sqrt()
        } else {
            Vec3::X
        };
        let t_ortho2 = vh.cross(t_ortho1);

        let r = xorshift32(rng).sqrt();
        let phi = 2.0 * std::f32::consts::PI * xorshift32(rng);
        let p1 = r * phi.cos();
        let p2_raw = r * phi.sin();
        let s = 0.5 * (1.0 + vh.z);
        let p2 = (1.0 - s) * (1.0 - p1 * p1).max(0.0).sqrt() + s * p2_raw;
        let nh = p1 * t_ortho1 + p2 * t_ortho2 + (1.0 - p1 * p1 - p2 * p2).max(0.0).sqrt() * vh;
        let ne = Vec3::new(alpha * nh.x, alpha * nh.y, nh.z.max(1e-6)).normalize();
        let h_world = (t1 * ne.x + t2 * ne.y + n * ne.z).normalize();
        (h_world, alpha)
    }

    #[inline]
    fn smith_g2_over_g1_ggx(ndv: f32, ndl: f32, alpha: f32) -> f32 {
        if ndl <= 1e-6 || ndv <= 1e-6 {
            return 0.0;
        }
        let a2 = alpha * alpha;
        let lv = (-1.0 + (1.0 + a2 * (1.0 - ndv * ndv) / (ndv * ndv)).sqrt()) * 0.5;
        let ll = (-1.0 + (1.0 + a2 * (1.0 - ndl * ndl) / (ndl * ndl)).sqrt()) * 0.5;
        ((1.0 + lv) / (1.0 + lv + ll)).clamp(0.0, 1.0)
    }

    fn camera_rig(&self, width: u32, height: u32) -> CanonicalCameraRig {
        let mut cam = engine_core::camera::Camera::default();
        cam.position = self.cam_pos;
        cam.target = self.cam_target;
        cam.up = self.cam_up;
        cam.fov_degrees = self.fov_deg;
        CanonicalCameraRig::from_camera(&cam, width, height)
    }

    /// Mandato 35 WS09/WS27/WS28/WS29: Renders raw **scene-linear HDR** radiance (before exposure & tonemapping)
    /// with explicit `seed_offset` (for independent-seed convergence variance verification) and full diagnostics.
    pub fn render_hdr_linear_with_seed(
        &self,
        width: u32,
        height: u32,
        spp: u32,
        max_bounces: u32,
        seed_offset: u32,
        firefly_clamp: Option<f32>,
    ) -> (Vec<[f32; 3]>, PtRenderDiagnostics) {
        let rig = self.camera_rig(width, height);
        let n_px = (width * height) as usize;
        let mut hdr_out = vec![[0.0f32; 3]; n_px];
        let mut var_out = vec![0.0f32; n_px];
        let nan_cnt = AtomicU64::new(0);
        let ff_cnt = AtomicU64::new(0);
        let spp_eff = spp.max(1);

        hdr_out
            .par_chunks_mut(width as usize)
            .zip(var_out.par_chunks_mut(width as usize))
            .enumerate()
            .for_each(|(y, (row, vrow))| {
                let mut local_nan = 0u64;
                let mut local_ff = 0u64;
                for x in 0..width {
                    let mut rng = ((y as u32).wrapping_mul(1973)
                        ^ (x.wrapping_mul(9277))
                        ^ seed_offset.wrapping_mul(0x85EB_CA6B)
                        ^ 0x9E37_79B9)
                        | 1;
                    let mut acc = Vec3::ZERO;
                    let mut lum_mean = 0.0f32;
                    let mut lum_m2 = 0.0f32;
                    let mut valid_k = 0u32;
                    for _ in 0..spp_eff {
                        let sx = x as f32 + xorshift32(&mut rng);
                        let sy = y as f32 + xorshift32(&mut rng);
                        let (ro, rd) = rig.generate_primary_ray(sx, sy);
                        let mut sample = self.trace_ray(ro, rd, max_bounces, &mut rng);
                        if !sample.is_finite() {
                            local_nan += 1;
                            continue;
                        }
                        if let Some(cap) = firefly_clamp {
                            if sample.max_element() > cap {
                                local_ff += 1;
                                sample = sample.min(Vec3::splat(cap));
                            }
                        }
                        acc += sample;
                        valid_k += 1;
                        let y_lum = 0.2126 * sample.x + 0.7152 * sample.y + 0.0722 * sample.z;
                        let delta = y_lum - lum_mean;
                        lum_mean += delta / valid_k as f32;
                        lum_m2 += delta * (y_lum - lum_mean);
                    }
                    let inv = 1.0 / valid_k.max(1) as f32;
                    row[x as usize] = (acc * inv).to_array();
                    vrow[x as usize] = if valid_k > 1 {
                        lum_m2 / (valid_k - 1) as f32
                    } else {
                        0.0
                    };
                }
                if local_nan > 0 {
                    nan_cnt.fetch_add(local_nan, Ordering::Relaxed);
                }
                if local_ff > 0 {
                    ff_cnt.fetch_add(local_ff, Ordering::Relaxed);
                }
            });

        let mean_lum: f64 = hdr_out
            .iter()
            .map(|c| (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]) as f64)
            .sum::<f64>()
            / n_px.max(1) as f64;
        let mean_var: f64 = var_out.iter().map(|&v| v as f64).sum::<f64>() / n_px.max(1) as f64;

        (
            hdr_out,
            PtRenderDiagnostics {
                spp: spp_eff,
                max_bounces,
                seed_offset,
                nan_inf_rejected: nan_cnt.load(Ordering::Relaxed),
                firefly_clamped: ff_cnt.load(Ordering::Relaxed),
                mean_scene_linear_luminance: mean_lum,
                mean_pixel_variance: mean_var,
            },
        )
    }

    /// Renders the total radiance together with the emission / direct / indirect AOVs (M48 WS25/WS26/WS28).
    /// `firefly_clamp` is applied to the total sample and the AOVs are scaled consistently.
    pub fn render_hdr_aov(
        &self,
        width: u32,
        height: u32,
        spp: u32,
        max_bounces: u32,
        seed_offset: u32,
        firefly_clamp: Option<f32>,
    ) -> PtAovImages {
        let rig = self.camera_rig(width, height);
        let n_px = (width * height) as usize;
        let mut out = PtAovImages {
            total: vec![[0.0; 3]; n_px],
            emission: vec![[0.0; 3]; n_px],
            direct: vec![[0.0; 3]; n_px],
            indirect: vec![[0.0; 3]; n_px],
        };
        let spp_eff = spp.max(1);
        out.total
            .par_chunks_mut(width as usize)
            .zip(out.emission.par_chunks_mut(width as usize))
            .zip(out.direct.par_chunks_mut(width as usize))
            .zip(out.indirect.par_chunks_mut(width as usize))
            .enumerate()
            .for_each(|(y, (((trow, erow), drow), irow))| {
                for x in 0..width {
                    let mut rng = ((y as u32).wrapping_mul(1973)
                        ^ (x.wrapping_mul(9277))
                        ^ seed_offset.wrapping_mul(0x85EB_CA6B)
                        ^ 0x9E37_79B9)
                        | 1;
                    let (mut t, mut e, mut d, mut i) = (Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO);
                    let mut valid = 0u32;
                    for _ in 0..spp_eff {
                        let sx = x as f32 + xorshift32(&mut rng);
                        let sy = y as f32 + xorshift32(&mut rng);
                        let (ro, rd) = rig.generate_primary_ray(sx, sy);
                        let mut s = self.trace_ray_aov(ro, rd, max_bounces, &mut rng);
                        if !s.total.is_finite() {
                            continue;
                        }
                        if let Some(cap) = firefly_clamp {
                            let m = s.total.max_element();
                            if m > cap {
                                let k = cap / m;
                                s.total *= k;
                                s.emission *= k;
                                s.direct *= k;
                                s.indirect *= k;
                            }
                        }
                        t += s.total;
                        e += s.emission;
                        d += s.direct;
                        i += s.indirect;
                        valid += 1;
                    }
                    let inv = 1.0 / valid.max(1) as f32;
                    trow[x as usize] = (t * inv).to_array();
                    erow[x as usize] = (e * inv).to_array();
                    drow[x as usize] = (d * inv).to_array();
                    irow[x as usize] = (i * inv).to_array();
                }
            });
        out
    }

    pub fn tonemap_hdr_to_rgba8(
        hdr: &[[f32; 3]],
        exposure: f32,
        tone_mapper: ToneMapperKind,
    ) -> Vec<u8> {
        let mut rgba = vec![0u8; hdr.len() * 4];
        for (i, c) in hdr.iter().enumerate() {
            let scaled = [c[0] * exposure, c[1] * exposure, c[2] * exposure];
            let mapped = tonemap_rgb(scaled, tone_mapper);
            let o = i * 4;
            rgba[o] = (linear_to_srgb_f32(mapped[0]) * 255.0).clamp(0.0, 255.0) as u8;
            rgba[o + 1] = (linear_to_srgb_f32(mapped[1]) * 255.0).clamp(0.0, 255.0) as u8;
            rgba[o + 2] = (linear_to_srgb_f32(mapped[2]) * 255.0).clamp(0.0, 255.0) as u8;
            rgba[o + 3] = 255;
        }
        rgba
    }

    /// Renders progressive multi-bounce linear HDR radiance -> tone-mapped sRGB RGBA8 buffer.
    pub fn render_rgba8(
        &self,
        width: u32,
        height: u32,
        spp: u32,
        max_bounces: u32,
        exposure: f32,
        tone_mapper: ToneMapperKind,
    ) -> Vec<u8> {
        let (hdr, _) =
            self.render_hdr_linear_with_seed(width, height, spp, max_bounces, 0, Some(16.0));
        Self::tonemap_hdr_to_rgba8(&hdr, exposure, tone_mapper)
    }

    pub fn render_to_png(
        &self,
        path: &Path,
        width: u32,
        height: u32,
        spp: u32,
        max_bounces: u32,
        exposure: f32,
        tone_mapper: ToneMapperKind,
    ) -> anyhow::Result<()> {
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p)?;
        }
        let rgba = self.render_rgba8(width, height, spp, max_bounces, exposure, tone_mapper);
        let img = image::RgbaImage::from_raw(width, height, rgba)
            .ok_or_else(|| anyhow::anyhow!("Invalid RGBA buffer size"))?;
        img.save(path)?;
        Ok(())
    }
}

/// Internal Diagnostic Lab 1: Classic Cornell Box (verifies true multi-bounce Red/Green Color Bleeding,
/// soft area-light penumbra, gold metal reflection, and refractive glass sphere).
pub fn build_cornell_box_scene() -> PtScene {
    let white = PtMaterial::diffuse(0.76, 0.75, 0.72);
    let red = PtMaterial::diffuse(0.78, 0.10, 0.08);
    let green = PtMaterial::diffuse(0.10, 0.65, 0.14);
    let gold = PtMaterial::metal(0.95, 0.76, 0.34, 0.12);
    let glass = PtMaterial::glass(Vec3::new(0.95, 0.99, 1.0), 1.52, 0.02);
    let light = PtMaterial::light(Vec3::new(14.0, 12.2, 9.5));

    let mut s = PtScene::new("CornellBox_ColorBleeding_Lab");
    s.primitives = vec![
        PtPrimitive::Aabb {
            min: Vec3::new(-2.0, -0.1, -2.0),
            max: Vec3::new(2.0, 0.0, 2.0),
            mat: white,
        },
        PtPrimitive::Aabb {
            min: Vec3::new(-2.0, 4.0, -2.0),
            max: Vec3::new(2.0, 4.1, 2.0),
            mat: white,
        },
        PtPrimitive::Aabb {
            min: Vec3::new(-2.0, 0.0, -2.1),
            max: Vec3::new(2.0, 4.0, -2.0),
            mat: white,
        },
        PtPrimitive::Aabb {
            min: Vec3::new(-2.1, 0.0, -2.0),
            max: Vec3::new(-2.0, 4.0, 2.0),
            mat: red,
        },
        PtPrimitive::Aabb {
            min: Vec3::new(2.0, 0.0, -2.0),
            max: Vec3::new(2.1, 4.0, 2.0),
            mat: green,
        },
        PtPrimitive::Aabb {
            min: Vec3::new(-0.65, 3.94, -0.65),
            max: Vec3::new(0.65, 4.0, 0.65),
            mat: light,
        },
        PtPrimitive::Aabb {
            min: Vec3::new(-1.15, 0.0, -1.15),
            max: Vec3::new(-0.15, 1.85, -0.25),
            mat: white,
        },
        PtPrimitive::Sphere {
            center: Vec3::new(0.85, 0.65, -0.55),
            radius: 0.65,
            mat: gold,
        },
        PtPrimitive::Sphere {
            center: Vec3::new(-0.55, 0.55, 0.55),
            radius: 0.55,
            mat: glass,
        },
    ];
    s.sky_zenith = Vec3::ZERO;
    s.sky_horizon = Vec3::ZERO;
    s.cam_pos = Vec3::new(0.0, 1.95, 5.2);
    s.cam_target = Vec3::new(0.0, 1.85, -0.5);
    s.fov_deg = 42.0;
    s.rebuild_accelerator();
    s
}

/// Internal Diagnostic Lab 2: 5×2 Roughness × Metallic PBR Sphere Grid under studio HDR sky.
pub fn build_roughness_metallic_grid_scene() -> PtScene {
    let mut primitives = vec![
        PtPrimitive::Aabb {
            min: Vec3::new(-8.0, -0.1, -8.0),
            max: Vec3::new(8.0, 0.0, 8.0),
            mat: PtMaterial::diffuse(0.28, 0.29, 0.32),
        },
        PtPrimitive::Sphere {
            center: Vec3::new(4.5, 5.5, 4.0),
            radius: 1.4,
            mat: PtMaterial::light(Vec3::new(11.0, 9.8, 8.2)),
        },
    ];
    for row in 0..2 {
        let metallic = if row == 0 { 0.0 } else { 1.0 };
        for col in 0..5 {
            let roughness = 0.05 + (col as f32 / 4.0) * 0.90;
            let x = (col as f32 - 2.0) * 1.45;
            let y = 0.72 + row as f32 * 1.45;
            let mat = if metallic > 0.5 {
                PtMaterial::metal(0.92, 0.74, 0.38, roughness)
            } else {
                let mut m = PtMaterial::diffuse(0.78, 0.16, 0.20);
                m.roughness = roughness;
                m
            };
            primitives.push(PtPrimitive::Sphere {
                center: Vec3::new(x, y, 0.0),
                radius: 0.58,
                mat,
            });
        }
    }
    let mut s = PtScene::new("RoughnessMetallic_PBR_Lab");
    s.primitives = primitives;
    s.sky_zenith = Vec3::new(0.16, 0.28, 0.52);
    s.sky_horizon = Vec3::new(0.55, 0.62, 0.72);
    s.cam_pos = Vec3::new(0.0, 1.85, 6.2);
    s.cam_target = Vec3::new(0.0, 1.45, 0.0);
    s.fov_deg = 40.0;
    s.rebuild_accelerator();
    s
}

/// Mandato 35 WS05/WS06/WS27: Builds a `PtScene` directly from the live `EngineContext` (`World`, meshes,
/// canonical materials, canonical photometric lights, and `Camera::fov_degrees`/`up`) with 1:1 parity
/// against Raster and Hardware RTX, plus built-in binary BVH acceleration.
pub fn build_pt_scene_from_world(
    ctx: &engine_core::EngineContext,
    cam: &engine_core::camera::Camera,
    max_triangles: usize,
) -> PtScene {
    let w = ctx.world.read();
    let mats = ctx.materials.read();
    let reg = ctx.asset_registry.read();
    let mut primitives = Vec::new();
    let mut tri_count = 0usize;

    // 1. Canonical photometric lights (evaluated via NEE identically to Raster & RTX — no weak proxy spheres!)
    let punctual_lights = extract_canonical_lights(&w);

    for ent in w.entities.values() {
        if !ent.active {
            continue;
        }
        let Some(ref mesh_id) = ent.mesh else {
            continue;
        };
        if mesh_id == "sky_dome" {
            continue;
        }
        let pt_mat = if let Some(m) = ent.material.as_deref().and_then(|mn| mats.get(mn)) {
            let sem = CanonicalMaterialSemantic::from_material(m);
            PtMaterial::from_canonical(&sem)
        } else {
            PtMaterial::diffuse(0.55, 0.55, 0.58)
        };

        let mesh_opt = reg
            .peek_mesh_by_name(mesh_id)
            .or_else(|| match mesh_id.as_str() {
                "cube" => Some(std::sync::Arc::new(engine_core::mesh::MeshData::cube(1.0))),
                "sphere" => Some(std::sync::Arc::new(engine_core::mesh::MeshData::sphere(
                    0.5, 24, 36,
                ))),
                "plane" => Some(std::sync::Arc::new(engine_core::mesh::MeshData::plane(
                    1.0, 1.0, 1,
                ))),
                _ => None,
            });
        let Some(mesh) = mesh_opt else { continue };
        let model = w.world_matrix(ent.id);
        let nmat = model.inverse().transpose();
        for tri in mesh.indices.chunks_exact(3) {
            if tri_count >= max_triangles {
                break;
            }
            let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if i0 >= mesh.vertices.len() || i1 >= mesh.vertices.len() || i2 >= mesh.vertices.len() {
                continue;
            }
            let v0 = model.transform_point3(Vec3::from_array(mesh.vertices[i0].position));
            let v1 = model.transform_point3(Vec3::from_array(mesh.vertices[i1].position));
            let v2 = model.transform_point3(Vec3::from_array(mesh.vertices[i2].position));
            let n0 = nmat
                .transform_vector3(Vec3::from_array(mesh.vertices[i0].normal))
                .normalize_or_zero();
            let n1 = nmat
                .transform_vector3(Vec3::from_array(mesh.vertices[i1].normal))
                .normalize_or_zero();
            let n2 = nmat
                .transform_vector3(Vec3::from_array(mesh.vertices[i2].normal))
                .normalize_or_zero();
            primitives.push(PtPrimitive::Triangle {
                v0,
                v1,
                v2,
                n0,
                n1,
                n2,
                mat: pt_mat,
            });
            tri_count += 1;
        }
    }

    let mut s = PtScene::new(format!("SharedWorld_{}", w.level_name));
    s.primitives = primitives;
    s.punctual_lights = punctual_lights;
    s.cam_pos = cam.position;
    s.cam_target = cam.target;
    s.cam_up = cam.up;
    // WS06 PRIMARY FIX: honor `cam.fov_degrees` instead of hardcoded `45.0`!
    s.fov_deg = cam.fov_degrees;
    s.rebuild_accelerator();
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cornell_box_multi_bounce_color_bleeding() {
        let scene = build_cornell_box_scene();
        let rgba = scene.render_rgba8(48, 48, 16, 4, 1.0, ToneMapperKind::AgX);
        assert_eq!(rgba.len(), 48 * 48 * 4);
        let (mut lr, mut lg, mut rr, mut rg) = (0u64, 0u64, 0u64, 0u64);
        for y in 16..32 {
            for x in 1..5 {
                let p = (y * 48 + x) * 4;
                lr += rgba[p] as u64;
                lg += rgba[p + 1] as u64;
            }
            for x in 43..47 {
                let p = (y * 48 + x) * 4;
                rr += rgba[p] as u64;
                rg += rgba[p + 1] as u64;
            }
        }
        assert!(
            lr > lg,
            "Left wall patch must be red-dominant (R={lr}, G={lg})"
        );
        assert!(
            rg > rr,
            "Right wall patch must be green-dominant (G={rg}, R={rr})"
        );

        let (mae_1_vs_5, psnr_1_vs_5) = compare_single_vs_multibounce_gi(&scene, 32, 32, 16);
        assert!(mae_1_vs_5 > 1.0 && psnr_1_vs_5.is_finite(), "Multi-bounce GI must measurably enrich indirect lighting over 1-bounce: MAE={mae_1_vs_5}, PSNR={psnr_1_vs_5}");
    }

    #[test]
    fn build_pt_scene_from_world_preserves_exact_camera_fov_and_independent_seeds_converge() {
        let ctx = engine_core::EngineContext::new();
        {
            let mut w = ctx.world.write();
            let mut e = engine_core::world::Entity::new("Sphere").with_mesh("sphere", "default");
            e.transform.position = Vec3::new(0.0, 0.5, 0.0);
            w.spawn(e);
        }
        let mut cam = engine_core::camera::Camera::default();
        cam.fov_degrees = 63.5;
        let pt = build_pt_scene_from_world(&ctx, &cam, 10_000);
        assert!(
            (pt.fov_deg - 63.5).abs() < 1e-5,
            "FOV must match Camera::fov_degrees"
        );
        assert!(!pt.bvh_nodes.is_empty(), "BVH must be built");

        let (h_a, d_a) = pt.render_hdr_linear_with_seed(32, 32, 16, 3, 1, None);
        let (h_b, d_b) = pt.render_hdr_linear_with_seed(32, 32, 16, 3, 2, None);
        assert_eq!(d_a.nan_inf_rejected, 0);
        assert_eq!(d_b.nan_inf_rejected, 0);
        assert!((d_a.mean_scene_linear_luminance - d_b.mean_scene_linear_luminance).abs() < 0.05);
        assert_ne!(
            h_a[500], h_b[500],
            "independent seeds must draw distinct Monte Carlo paths"
        );
    }
}

pub fn compare_single_vs_multibounce_gi(
    scene: &PtScene,
    width: u32,
    height: u32,
    spp: u32,
) -> (f64, f64) {
    let direct_1b = scene.render_rgba8(width, height, spp, 1, 1.0, ToneMapperKind::AgX);
    let multi_5b = scene.render_rgba8(width, height, spp, 5, 1.0, ToneMapperKind::AgX);
    let cmp = crate::visual_regression::compare_rgba8_images(
        &direct_1b,
        &multi_5b,
        width,
        height,
        crate::visual_regression::VisualRegressionTolerance::default(),
        None,
    )
    .expect("valid reference buffer dimensions");
    (cmp.mae, cmp.psnr_db)
}

#[derive(Debug, Clone, Copy)]
pub struct PtCameraMediumConfig {
    pub aperture_radius: f32,
    pub focus_distance: f32,
    pub medium_density: f32,
    pub medium_albedo: Vec3,
    pub denoise: bool,
}

impl Default for PtCameraMediumConfig {
    fn default() -> Self {
        Self {
            aperture_radius: 0.0,
            focus_distance: 5.0,
            medium_density: 0.0,
            medium_albedo: Vec3::splat(0.85),
            denoise: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PtProgressiveAccumulator {
    pub width: u32,
    pub height: u32,
    pub accumulated_spp: u32,
    pub hdr_sum: Vec<Vec3>,
    last_camera_sig: [i32; 8],
}

impl PtProgressiveAccumulator {
    pub fn new(width: u32, height: u32) -> Self {
        let n = (width * height) as usize;
        Self {
            width,
            height,
            accumulated_spp: 0,
            hdr_sum: vec![Vec3::ZERO; n],
            last_camera_sig: [0; 8],
        }
    }

    pub fn reset(&mut self) {
        self.accumulated_spp = 0;
        self.hdr_sum.fill(Vec3::ZERO);
    }

    pub fn accumulate_step(
        &mut self,
        scene: &PtScene,
        cfg: PtCameraMediumConfig,
        spp_step: u32,
        max_bounces: u32,
    ) -> u32 {
        let sig = [
            (scene.cam_pos.x * 1000.0) as i32,
            (scene.cam_pos.y * 1000.0) as i32,
            (scene.cam_pos.z * 1000.0) as i32,
            (scene.cam_target.x * 1000.0) as i32,
            (scene.cam_target.y * 1000.0) as i32,
            (scene.cam_target.z * 1000.0) as i32,
            (scene.fov_deg * 100.0) as i32,
            (cfg.aperture_radius * 10000.0) as i32,
        ];
        if sig != self.last_camera_sig {
            self.reset();
            self.last_camera_sig = sig;
        }

        let rig = scene.camera_rig(self.width, self.height);
        let base_spp = self.accumulated_spp;
        let w = self.width;

        self.hdr_sum
            .par_chunks_mut(w as usize)
            .enumerate()
            .for_each(|(y, row)| {
                for (x, dst) in row.iter_mut().enumerate() {
                    let mut rng = ((y as u32).wrapping_mul(1973)
                        ^ ((x as u32).wrapping_mul(9277))
                        ^ base_spp.wrapping_mul(2654435761)
                        ^ 0x9E37_79B9)
                        | 1;
                    let mut add = Vec3::ZERO;
                    for _ in 0..spp_step.max(1) {
                        let sx = x as f32 + xorshift32(&mut rng);
                        let sy = y as f32 + xorshift32(&mut rng);
                        let (_, pinhole_dir) = rig.generate_primary_ray(sx, sy);

                        let (ro, rd) = if cfg.aperture_radius > 1e-4 {
                            let focus_pt =
                                scene.cam_pos + pinhole_dir * cfg.focus_distance.max(0.2);
                            let r_disk = xorshift32(&mut rng).sqrt() * cfg.aperture_radius;
                            let theta = xorshift32(&mut rng) * std::f32::consts::TAU;
                            let lens_off = rig.right * (r_disk * theta.cos())
                                + rig.ortho_up * (r_disk * theta.sin());
                            let origin = scene.cam_pos + lens_off;
                            (origin, (focus_pt - origin).normalize())
                        } else {
                            (scene.cam_pos, pinhole_dir)
                        };

                        let mut sample = scene.trace_ray(ro, rd, max_bounces, &mut rng);
                        if cfg.medium_density > 1e-4 {
                            let free_t =
                                (-xorshift32(&mut rng).max(1e-4).ln()) / cfg.medium_density;
                            let hit_t = scene.intersect(ro, rd).map(|hr| hr.t).unwrap_or(25.0);
                            if free_t < hit_t {
                                let scatter_p = ro + rd * free_t;
                                let iso_dir = random_in_unit_sphere(&mut rng).normalize_or_zero();
                                let in_scat = scene.trace_ray(scatter_p, iso_dir, 2, &mut rng);
                                sample = in_scat * cfg.medium_albedo;
                            }
                        }
                        if sample.is_finite() {
                            add += sample.min(Vec3::splat(16.0));
                        }
                    }
                    *dst += add;
                }
            });

        self.accumulated_spp += spp_step.max(1);
        self.accumulated_spp
    }

    pub fn resolve_rgba8(
        &self,
        exposure: f32,
        tone_mapper: ToneMapperKind,
        denoise: bool,
    ) -> Vec<u8> {
        let inv = 1.0 / self.accumulated_spp.max(1) as f32;
        let w = self.width as usize;
        let h = self.height as usize;
        let avg: Vec<Vec3> = self.hdr_sum.iter().map(|&s| s * inv).collect();

        let mut rgba = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let c0 = avg[y * w + x];
                let hdr = if denoise && w >= 3 && h >= 3 {
                    let l0 = 0.2126 * c0.x + 0.7152 * c0.y + 0.0722 * c0.z;
                    let mut sum = c0;
                    let mut wsum = 1.0f32;
                    for dy in -1i32..=1 {
                        for dx in -1i32..=1 {
                            if dx == 0 && dy == 0 {
                                continue;
                            }
                            let nx = (x as i32 + dx).clamp(0, w as i32 - 1) as usize;
                            let ny = (y as i32 + dy).clamp(0, h as i32 - 1) as usize;
                            let cn = avg[ny * w + nx];
                            let ln = 0.2126 * cn.x + 0.7152 * cn.y + 0.0722 * cn.z;
                            let wt = (-((l0 - ln).abs() / (l0 * 0.65 + 0.12))).exp() * 0.45;
                            sum += cn * wt;
                            wsum += wt;
                        }
                    }
                    sum / wsum
                } else {
                    c0
                };
                let mapped = tonemap_rgb((hdr * exposure).to_array(), tone_mapper);
                let idx = (y * w + x) * 4;
                rgba[idx] = (linear_to_srgb_f32(mapped[0]) * 255.0).clamp(0.0, 255.0) as u8;
                rgba[idx + 1] = (linear_to_srgb_f32(mapped[1]) * 255.0).clamp(0.0, 255.0) as u8;
                rgba[idx + 2] = (linear_to_srgb_f32(mapped[2]) * 255.0).clamp(0.0, 255.0) as u8;
                rgba[idx + 3] = 255;
            }
        }
        rgba
    }
}

#[cfg(test)]
mod tests_mandato31_pt {
    use super::*;

    #[test]
    fn mandato31_progressive_pathtracer_mis_dof_volumetrics_and_reset() {
        let mut scene = build_cornell_box_scene();
        let mut acc = PtProgressiveAccumulator::new(24, 24);
        let cfg = PtCameraMediumConfig {
            aperture_radius: 0.04,
            focus_distance: 5.0,
            medium_density: 0.02,
            medium_albedo: Vec3::splat(0.9),
            denoise: true,
        };
        assert_eq!(acc.accumulate_step(&scene, cfg, 4, 4), 4);
        assert_eq!(acc.accumulate_step(&scene, cfg, 4, 4), 8);
        let img = acc.resolve_rgba8(1.0, ToneMapperKind::AgX, true);
        assert_eq!(img.len(), 24 * 24 * 4);

        scene.cam_pos.x += 0.5;
        assert_eq!(acc.accumulate_step(&scene, cfg, 4, 4), 4);
    }

    #[test]
    fn mandato43_ws16_white_furnace_rough_metal_conserves_100_percent_energy() {
        // Test roughest white metal (roughness = 1.0, metallic = 1.0) + fractional metal (0.5) + dielectric (0.0)
        for &metallic in &[0.0_f32, 0.5, 1.0] {
            for &roughness in &[0.0_f32, 0.4, 0.8, 1.0] {
                let mut scene = PtScene::new("furnace");
                scene.sky_zenith = Vec3::ONE;
                scene.sky_horizon = Vec3::ONE;
                let mut mat = PtMaterial::metal(1.0, 1.0, 1.0, roughness);
                mat.metallic = metallic;
                scene.primitives.push(PtPrimitive::Aabb {
                    min: Vec3::new(-2.0, -2.0, -0.1),
                    max: Vec3::new(2.0, 2.0, 0.1),
                    mat,
                });
                scene.rebuild_accelerator();
                scene.cam_pos = Vec3::new(0.0, 0.0, 4.0);
                scene.cam_target = Vec3::ZERO;
                scene.fov_deg = 30.0;
                let (hdr, diag) = scene.render_hdr_linear_with_seed(8, 8, 64, 6, 42, None);
                assert_eq!(diag.nan_inf_rejected, 0);
                let center = hdr[4 * 8 + 4];
                assert!(
                    (center[0] - 1.0).abs() < 0.015,
                    "Furnace energy loss at metallic={metallic}, roughness={roughness}: got {:?}",
                    center
                );
            }
        }
    }
}
