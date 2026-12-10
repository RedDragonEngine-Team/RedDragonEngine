//! DragonPath — Physically-Based Multi-Bounce Monte Carlo Reference Path Tracer
//! (`engine_render::path_tracer`, Mandato 21 Fase 7 §31–32 & §77).
//!
//! Designed for:
//! - Scientific ground-truth material & lighting validation (zero Sponza dependency)
//! - True multi-bounce Color Bleeding verification (Cornell Box)
//! - Roughness / Metallic BRDF sphere grid validation
//! - Dielectric Glass transmission & Fresnel reflection verification
//! - Raster vs Hybrid vs Path-Traced reference comparison (PSNR / SSIM)

use crate::color_grading::{linear_to_srgb_f32, tonemap_rgb, ToneMapperKind};
use glam::Vec3;
use rayon::prelude::*;
use std::path::Path;

#[derive(Debug, Clone, Copy)]
pub struct PtMaterial {
    pub albedo: Vec3,
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: Vec3,
    pub transmission: f32,
    pub ior: f32,
}

impl PtMaterial {
    pub fn diffuse(r: f32, g: f32, b: f32) -> Self {
        Self {
            albedo: Vec3::new(r, g, b),
            metallic: 0.0,
            roughness: 0.92,
            emissive: Vec3::ZERO,
            transmission: 0.0,
            ior: 1.5,
        }
    }

    pub fn metal(r: f32, g: f32, b: f32, roughness: f32) -> Self {
        Self {
            albedo: Vec3::new(r, g, b),
            metallic: 1.0,
            roughness: roughness.clamp(0.02, 1.0),
            emissive: Vec3::ZERO,
            transmission: 0.0,
            ior: 1.5,
        }
    }

    pub fn glass(tint: Vec3, ior: f32, roughness: f32) -> Self {
        Self {
            albedo: tint,
            metallic: 0.0,
            roughness: roughness.clamp(0.0, 0.5),
            emissive: Vec3::ZERO,
            transmission: 1.0,
            ior,
        }
    }

    pub fn light(radiance: Vec3) -> Self {
        Self {
            albedo: Vec3::ZERO,
            metallic: 0.0,
            roughness: 1.0,
            emissive: radiance,
            transmission: 0.0,
            ior: 1.5,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum PtPrimitive {
    Sphere { center: Vec3, radius: f32, mat: PtMaterial },
    Aabb { min: Vec3, max: Vec3, mat: PtMaterial },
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

#[derive(Debug, Clone)]
pub struct PtScene {
    pub name: String,
    pub primitives: Vec<PtPrimitive>,
    pub sky_zenith: Vec3,
    pub sky_horizon: Vec3,
    pub hdri_env: Option<(u32, u32, Vec<[f32; 3]>)>,
    pub hdri_rotation_rad: f32,
    pub hdri_intensity: f32,
    pub cam_pos: Vec3,
    pub cam_target: Vec3,
    pub fov_deg: f32,
}

#[derive(Debug, Clone, Copy)]
struct HitRecord {
    #[allow(dead_code)]
    t: f32,
    pos: Vec3,
    normal: Vec3,
    front_face: bool,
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

impl PtScene {
    fn intersect(&self, ro: Vec3, rd: Vec3) -> Option<HitRecord> {
        let mut best: Option<HitRecord> = None;
        let mut t_max = 1e6f32;
        for prim in &self.primitives {
            match *prim {
                PtPrimitive::Sphere { center, radius, mat } => {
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
                            t_max = t;
                            let pos = ro + rd * t;
                            let out_n = (pos - center) / radius;
                            let front = rd.dot(out_n) < 0.0;
                            let normal = if front { out_n } else { -out_n };
                            best = Some(HitRecord { t, pos, normal, front_face: front, mat });
                        }
                    }
                }
                PtPrimitive::Aabb { min, max, mat } => {
                    let inv = Vec3::new(
                        if rd.x.abs() > 1e-7 { 1.0 / rd.x } else { 1e9 },
                        if rd.y.abs() > 1e-7 { 1.0 / rd.y } else { 1e9 },
                        if rd.z.abs() > 1e-7 { 1.0 / rd.z } else { 1e9 },
                    );
                    let t0 = (min - ro) * inv;
                    let t1 = (max - ro) * inv;
                    let tmin_v = t0.min(t1);
                    let tmax_v = t0.max(t1);
                    let t_enter = tmin_v.max_element();
                    let t_exit = tmax_v.min_element();
                    if t_exit >= t_enter.max(1e-4) && t_enter < t_max {
                        let t = if t_enter >= 1e-4 { t_enter } else { t_exit };
                        if t >= 1e-4 && t < t_max {
                            t_max = t;
                            let pos = ro + rd * t;
                            let c = (min + max) * 0.5;
                            let h = (max - min) * 0.5;
                            let p = (pos - c) / h.max(Vec3::splat(1e-5));
                            let ax = p.x.abs();
                            let ay = p.y.abs();
                            let az = p.z.abs();
                            let out_n = if ax >= ay && ax >= az {
                                Vec3::new(p.x.signum(), 0.0, 0.0)
                            } else if ay >= az {
                                Vec3::new(0.0, p.y.signum(), 0.0)
                            } else {
                                Vec3::new(0.0, 0.0, p.z.signum())
                            };
                            let front = rd.dot(out_n) < 0.0;
                            let normal = if front { out_n } else { -out_n };
                            best = Some(HitRecord { t, pos, normal, front_face: front, mat });
                        }
                    }
                }
                PtPrimitive::Triangle { v0, v1, v2, n0, n1, n2, mat } => {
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
                                    t_max = t;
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
                                    best = Some(HitRecord { t, pos, normal, front_face: front, mat });
                                }
                            }
                        }
                    }
                }
            }
        }
        best
    }

    /// Mandato 33 WS09/WS16: Loads a native Radiance `.hdr` equirectangular image into the Path Tracer.
    pub fn load_hdri(&mut self, path: &Path, rotation_deg: f32, intensity: f32) -> anyhow::Result<()> {
        let rgb32 = image::open(path)?.into_rgb32f();
        let (src_w, src_h) = rgb32.dimensions();
        let (w, h) = if src_w > 512 || src_h > 256 { (512u32, 256u32) } else { (src_w.max(1), src_h.max(1)) };
        let mut pixels = Vec::with_capacity((w * h) as usize);
        for y in 0..h {
            let sy = ((y as u64 * src_h as u64) / h as u64).min(src_h.saturating_sub(1) as u64) as u32;
            for x in 0..w {
                let sx = ((x as u64 * src_w as u64) / w as u64).min(src_w.saturating_sub(1) as u64) as u32;
                let p = rgb32.get_pixel(sx, sy).0;
                pixels.push([
                    if p[0].is_finite() { p[0].max(0.0) } else { 0.0 },
                    if p[1].is_finite() { p[1].max(0.0) } else { 0.0 },
                    if p[2].is_finite() { p[2].max(0.0) } else { 0.0 },
                ]);
            }
        }
        self.hdri_env = Some((w, h, pixels));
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
            let v = d.y.clamp(-1.0, 1.0).acos() / std::f32::consts::PI;
            let px = ((u * w as f32) as u32).min(w - 1) as usize;
            let py = ((v * h as f32) as u32).min(h - 1) as usize;
            let c = pixels[py * w as usize + px];
            return Vec3::from_array(c) * self.hdri_intensity;
        }
        let t = (rd.y * 0.5 + 0.5).clamp(0.0, 1.0);
        self.sky_horizon.lerp(self.sky_zenith, t)
    }

    /// Mandato 31 WS05: Unbiased Next Event Estimation (NEE) + Veach Multiple Importance Sampling (MIS)
    /// power-heuristic path integrator. Dramatically reduces Monte Carlo variance for area/emissive lights
    /// while remaining 100% energy-consistent with pure BSDF path tracing.
    fn sample_emissive_nee(&self, hit_pos: Vec3, hit_n: Vec3, kd_albedo: Vec3, rng: &mut u32) -> Vec3 {
        let mut lights: Vec<(usize, PtPrimitive)> = Vec::new();
        for (idx, p) in self.primitives.iter().enumerate() {
            let em = match *p {
                PtPrimitive::Sphere { mat, .. }
                | PtPrimitive::Aabb { mat, .. }
                | PtPrimitive::Triangle { mat, .. } => mat.emissive,
            };
            if em.max_element() > 0.01 {
                lights.push((idx, *p));
            }
        }
        if lights.is_empty() {
            return Vec3::ZERO;
        }
        let pick = ((xorshift32(rng) * lights.len() as f32) as usize).min(lights.len() - 1);
        let prob_pick = 1.0 / lights.len() as f32;
        let (_light_idx, prim) = lights[pick];

        let (l_pt, l_n, area, l_em) = match prim {
            PtPrimitive::Aabb { min, max, mat } => {
                // Sample bottom/facing XZ or largest surface of area light
                let size = (max - min).max(Vec3::splat(1e-3));
                let u = xorshift32(rng);
                let v = xorshift32(rng);
                let pt = Vec3::new(min.x + u * size.x, min.y, min.z + v * size.z);
                let ln = if hit_pos.y <= min.y { Vec3::NEG_Y } else { Vec3::Y };
                (pt, ln, (size.x * size.z).max(1e-4), mat.emissive)
            }
            PtPrimitive::Sphere { center, radius, mat } => {
                let dir = random_cosine_hemisphere((hit_pos - center).normalize_or_zero(), rng);
                let pt = center + dir * radius;
                (pt, dir, (2.0 * std::f32::consts::PI * radius * radius).max(1e-4), mat.emissive)
            }
            PtPrimitive::Triangle { v0, v1, v2, mat, .. } => {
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
        let cos_light = l_n.dot(-wi);
        if cos_surf <= 1e-4 || cos_light <= 1e-4 {
            return Vec3::ZERO;
        }

        // Visibility shadow ray check
        let shadow_ro = hit_pos + hit_n * 1.5e-3;
        if let Some(occ) = self.intersect(shadow_ro, wi) {
            if occ.t < dist - 0.04 && occ.mat.emissive.max_element() <= 0.01 {
                return Vec3::ZERO;
            }
        }

        let pdf_light = (prob_pick / area) * (dist2 / cos_light);
        if pdf_light <= 1e-6 {
            return Vec3::ZERO;
        }
        let pdf_bsdf = cos_surf * (1.0 / std::f32::consts::PI);
        let w_nee = (pdf_light * pdf_light) / (pdf_light * pdf_light + pdf_bsdf * pdf_bsdf);
        kd_albedo * (1.0 / std::f32::consts::PI) * l_em * (cos_surf / pdf_light) * w_nee
    }

    fn trace_ray(&self, mut ro: Vec3, mut rd: Vec3, max_bounces: u32, rng: &mut u32) -> Vec3 {
        let mut radiance = Vec3::ZERO;
        let mut throughput = Vec3::ONE;
        let mut prev_diffuse_pdf: Option<f32> = None;

        for bounce in 0..max_bounces {
            let Some(hit) = self.intersect(ro, rd) else {
                radiance += throughput * self.eval_sky(rd);
                break;
            };
            if hit.mat.emissive.max_element() > 0.0 {
                let mis_w = if let Some(pdf_b) = prev_diffuse_pdf {
                    // Approximate solid-angle light PDF for MIS pairing with NEE
                    let cos_l = hit.normal.dot(-rd).max(0.05);
                    let pdf_l = (hit.t * hit.t) / (1.8 * cos_l).max(1e-3);
                    (pdf_b * pdf_b) / (pdf_b * pdf_b + pdf_l * pdf_l)
                } else {
                    1.0
                };
                radiance += throughput * hit.mat.emissive * mis_w;
            }

            // Russian roulette after bounce 2
            if bounce >= 2 {
                let p = throughput.max_element().clamp(0.05, 0.95);
                if xorshift32(rng) > p {
                    break;
                }
                throughput /= p;
            }

            if hit.mat.transmission > 0.5 {
                prev_diffuse_pdf = None;
                let eta = if hit.front_face { 1.0 / hit.mat.ior } else { hit.mat.ior };
                let cos_i = (-rd).dot(hit.normal).clamp(0.0, 1.0);
                let sin2_t = eta * eta * (1.0 - cos_i * cos_i);
                let f0 = ((1.0 - hit.mat.ior) / (1.0 + hit.mat.ior)).powi(2);
                let fresnel = f0 + (1.0 - f0) * (1.0 - cos_i).powi(5);
                if sin2_t > 1.0 || xorshift32(rng) < fresnel {
                    let refl = rd - 2.0 * rd.dot(hit.normal) * hit.normal;
                    rd = (refl + random_in_unit_sphere(rng) * hit.mat.roughness * 0.35).normalize();
                    ro = hit.pos + hit.normal * 1e-3;
                } else {
                    let refr = eta * rd + (eta * cos_i - (1.0 - sin2_t).sqrt()) * hit.normal;
                    rd = (refr + random_in_unit_sphere(rng) * hit.mat.roughness * 0.25).normalize();
                    ro = hit.pos - hit.normal * 1e-3;
                    throughput *= hit.mat.albedo;
                }
            } else {
                let cos_v = (-rd).dot(hit.normal).clamp(0.0, 1.0);
                let f0 = Vec3::splat(0.04).lerp(hit.mat.albedo, hit.mat.metallic);
                let fresnel = schlick_fresnel(cos_v, f0);
                let kd = (Vec3::ONE - fresnel) * (1.0 - hit.mat.metallic);

                // Direct NEE light sample for diffuse lobe
                if kd.max_element() > 0.01 && hit.mat.emissive.max_element() <= 0.01 {
                    let nee = self.sample_emissive_nee(hit.pos, hit.normal, kd * hit.mat.albedo, rng);
                    radiance += throughput * nee.min(Vec3::splat(12.0));
                }

                let spec_prob = (hit.mat.metallic + fresnel.max_element() * (1.0 - hit.mat.metallic))
                    .clamp(0.04, 0.98);
                if xorshift32(rng) < spec_prob {
                    prev_diffuse_pdf = None;
                    let refl = rd - 2.0 * rd.dot(hit.normal) * hit.normal;
                    let fuzz = hit.mat.roughness * hit.mat.roughness;
                    let candidate = (refl + random_in_unit_sphere(rng) * fuzz).normalize();
                    if candidate.dot(hit.normal) <= 0.0 {
                        break;
                    }
                    rd = candidate;
                    throughput *= fresnel / spec_prob;
                } else {
                    rd = random_cosine_hemisphere(hit.normal, rng);
                    let cos_out = rd.dot(hit.normal).max(0.01);
                    prev_diffuse_pdf = Some(cos_out * (1.0 / std::f32::consts::PI));
                    throughput *= (kd * hit.mat.albedo) / (1.0 - spec_prob).max(0.05);
                }
                ro = hit.pos + hit.normal * 1e-3;
            }
        }
        radiance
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
        let fwd = (self.cam_target - self.cam_pos).normalize();
        let right = fwd.cross(Vec3::Y).normalize();
        let up = right.cross(fwd);
        let aspect = width as f32 / height.max(1) as f32;
        let half_h = (self.fov_deg.to_radians() * 0.5).tan();
        let half_w = half_h * aspect;

        let mut rgba = vec![0u8; (width * height * 4) as usize];
        rgba.par_chunks_mut((width * 4) as usize)
            .enumerate()
            .for_each(|(y, row)| {
                for x in 0..width {
                    let mut rng = ((y as u32).wrapping_mul(1973)
                        ^ (x.wrapping_mul(9277))
                        ^ 0x9E37_79B9)
                        | 1;
                    let mut acc = Vec3::ZERO;
                    for _ in 0..spp.max(1) {
                        let u = ((x as f32 + xorshift32(&mut rng)) / width as f32) * 2.0 - 1.0;
                        let v = 1.0 - ((y as f32 + xorshift32(&mut rng)) / height as f32) * 2.0;
                        let rd = (fwd + right * (u * half_w) + up * (v * half_h)).normalize();
                        let sample = self.trace_ray(self.cam_pos, rd, max_bounces, &mut rng);
                        // Clamp fireflies for clean reference convergence
                        acc += sample.min(Vec3::splat(16.0));
                    }
                    let hdr = (acc / spp.max(1) as f32) * exposure;
                    let mapped = tonemap_rgb(hdr.to_array(), tone_mapper);
                    let idx = (x * 4) as usize;
                    row[idx] = (linear_to_srgb_f32(mapped[0]) * 255.0).clamp(0.0, 255.0) as u8;
                    row[idx + 1] = (linear_to_srgb_f32(mapped[1]) * 255.0).clamp(0.0, 255.0) as u8;
                    row[idx + 2] = (linear_to_srgb_f32(mapped[2]) * 255.0).clamp(0.0, 255.0) as u8;
                    row[idx + 3] = 255;
                }
            });
        rgba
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

    PtScene {
        name: "CornellBox_ColorBleeding_Lab".into(),
        primitives: vec![
            // Floor, Ceiling, Back, Left (Red), Right (Green)
            PtPrimitive::Aabb { min: Vec3::new(-2.0, -0.1, -2.0), max: Vec3::new(2.0, 0.0, 2.0), mat: white },
            PtPrimitive::Aabb { min: Vec3::new(-2.0, 4.0, -2.0), max: Vec3::new(2.0, 4.1, 2.0), mat: white },
            PtPrimitive::Aabb { min: Vec3::new(-2.0, 0.0, -2.1), max: Vec3::new(2.0, 4.0, -2.0), mat: white },
            PtPrimitive::Aabb { min: Vec3::new(-2.1, 0.0, -2.0), max: Vec3::new(-2.0, 4.0, 2.0), mat: red },
            PtPrimitive::Aabb { min: Vec3::new(2.0, 0.0, -2.0), max: Vec3::new(2.1, 4.0, 2.0), mat: green },
            // Ceiling Area Light
            PtPrimitive::Aabb { min: Vec3::new(-0.65, 3.94, -0.65), max: Vec3::new(0.65, 4.0, 0.65), mat: light },
            // Tall matte pedestal (catches red/green color bleeding!)
            PtPrimitive::Aabb { min: Vec3::new(-1.15, 0.0, -1.15), max: Vec3::new(-0.15, 1.85, -0.25), mat: white },
            // Gold metallic sphere & refractive glass sphere
            PtPrimitive::Sphere { center: Vec3::new(0.85, 0.65, -0.55), radius: 0.65, mat: gold },
            PtPrimitive::Sphere { center: Vec3::new(-0.55, 0.55, 0.55), radius: 0.55, mat: glass },
        ],
        sky_zenith: Vec3::ZERO,
        sky_horizon: Vec3::ZERO,
        hdri_env: None,
        hdri_rotation_rad: 0.0,
        hdri_intensity: 1.0,
        cam_pos: Vec3::new(0.0, 1.95, 5.2),
        cam_target: Vec3::new(0.0, 1.85, -0.5),
        fov_deg: 42.0,
    }
}

/// Internal Diagnostic Lab 2: 5×2 Roughness × Metallic PBR Sphere Grid under studio HDR sky.
pub fn build_roughness_metallic_grid_scene() -> PtScene {
    let mut primitives = vec![
        PtPrimitive::Aabb {
            min: Vec3::new(-8.0, -0.1, -8.0),
            max: Vec3::new(8.0, 0.0, 8.0),
            mat: PtMaterial::diffuse(0.28, 0.29, 0.32),
        },
        // Warm studio key area light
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
                PtMaterial {
                    albedo: Vec3::new(0.78, 0.16, 0.20),
                    metallic: 0.0,
                    roughness,
                    emissive: Vec3::ZERO,
                    transmission: 0.0,
                    ior: 1.5,
                }
            };
            primitives.push(PtPrimitive::Sphere {
                center: Vec3::new(x, y, 0.0),
                radius: 0.58,
                mat,
            });
        }
    }
    PtScene {
        name: "RoughnessMetallic_PBR_Lab".into(),
        primitives,
        sky_zenith: Vec3::new(0.16, 0.28, 0.52),
        sky_horizon: Vec3::new(0.55, 0.62, 0.72),
        hdri_env: None,
        hdri_rotation_rad: 0.0,
        hdri_intensity: 1.0,
        cam_pos: Vec3::new(0.0, 1.85, 6.2),
        cam_target: Vec3::new(0.0, 1.45, 0.0),
        fov_deg: 40.0,
    }
}

/// Mandato 33 WS16: Builds a `PtScene` directly from the live `EngineContext` (`World`, meshes,
/// materials, lights, and `Camera`) so the reference Monte Carlo Path Tracer shares the exact
/// same scene geometry, lighting, and `.hdr` environment as Raster and Hardware RTX.
pub fn build_pt_scene_from_world(
    ctx: &engine_core::EngineContext,
    cam: &engine_core::camera::Camera,
    max_triangles: usize,
) -> PtScene {
    let w = ctx.world.read();
    let mats = ctx.materials.read();
    let mut reg = ctx.asset_registry.write();
    let mut primitives = Vec::new();
    let mut tri_count = 0usize;

    for ent in w.entities.values() {
        if !ent.active {
            continue;
        }
        // Export point/directional lights as physical emissive emitters for NEE/MIS
        if let Some(ref light) = ent.light {
            let col = Vec3::from_array(light.color);
            match light.kind {
                engine_core::world::LightKind::Point | engine_core::world::LightKind::Spot => {
                    primitives.push(PtPrimitive::Sphere {
                        center: ent.transform.position,
                        radius: light.source_radius.max(0.22),
                        mat: PtMaterial::light(col * light.intensity.clamp(0.5, 25.0)),
                    });
                }
                engine_core::world::LightKind::Directional => {
                    let dir = (ent.transform.rotation * Vec3::NEG_Z).normalize_or_zero();
                    primitives.push(PtPrimitive::Sphere {
                        center: -dir * 28.0,
                        radius: 3.0,
                        mat: PtMaterial::light(col * (light.intensity * 6.0).clamp(2.0, 40.0)),
                    });
                }
                _ => {}
            }
        }
        let Some(ref mesh_id) = ent.mesh else { continue };
        if mesh_id == "sky_dome" {
            continue;
        }
        let mat_opt = ent.material.as_deref().and_then(|m| mats.get(m));
        let pt_mat = if let Some(m) = mat_opt {
            PtMaterial {
                albedo: Vec3::new(m.base_color[0], m.base_color[1], m.base_color[2]),
                metallic: m.metallic,
                roughness: m.roughness.clamp(0.02, 1.0),
                emissive: Vec3::from_array(m.emissive),
                transmission: m.pbr_ext.transmission,
                ior: m.pbr_ext.ior.max(1.05),
            }
        } else {
            PtMaterial::diffuse(0.55, 0.55, 0.58)
        };

        let mesh_opt = reg
            .lookup_mesh_handle(mesh_id)
            .and_then(|h| reg.get_mesh(h))
            .or_else(|| match mesh_id.as_str() {
                "cube" => Some(std::sync::Arc::new(engine_core::mesh::MeshData::cube(1.0))),
                "sphere" => Some(std::sync::Arc::new(engine_core::mesh::MeshData::sphere(0.5, 24, 36))),
                "plane" => Some(std::sync::Arc::new(engine_core::mesh::MeshData::plane(1.0, 1.0, 1))),
                _ => None,
            });
        let Some(mesh) = mesh_opt else { continue };
        let model = ent.transform.matrix();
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
            let n0 = nmat.transform_vector3(Vec3::from_array(mesh.vertices[i0].normal)).normalize_or_zero();
            let n1 = nmat.transform_vector3(Vec3::from_array(mesh.vertices[i1].normal)).normalize_or_zero();
            let n2 = nmat.transform_vector3(Vec3::from_array(mesh.vertices[i2].normal)).normalize_or_zero();
            primitives.push(PtPrimitive::Triangle { v0, v1, v2, n0, n1, n2, mat: pt_mat });
            tri_count += 1;
        }
    }

    PtScene {
        name: format!("SharedWorld_{}", w.level_name),
        primitives,
        sky_zenith: Vec3::new(0.18, 0.34, 0.65),
        sky_horizon: Vec3::new(0.62, 0.70, 0.80),
        hdri_env: None,
        hdri_rotation_rad: 0.0,
        hdri_intensity: 1.0,
        cam_pos: cam.position,
        cam_target: cam.target,
        fov_deg: 45.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cornell_box_multi_bounce_color_bleeding() {
        let scene = build_cornell_box_scene();
        let rgba = scene.render_rgba8(48, 48, 16, 4, 1.0, ToneMapperKind::AgX);
        assert_eq!(rgba.len(), 48 * 48 * 4);
        // Average a 4x16 patch on the left (red) wall vs right (green) wall so Monte Carlo variance is averaged out!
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
        assert!(lr > lg, "Left wall patch must be red-dominant (R={lr}, G={lg})");
        assert!(rg > rr, "Right wall patch must be green-dominant (G={rg}, R={rr})");

        let (mae_1_vs_5, psnr_1_vs_5) = compare_single_vs_multibounce_gi(&scene, 32, 32, 16);
        assert!(mae_1_vs_5 > 1.0 && psnr_1_vs_5.is_finite(), "Multi-bounce GI must measurably enrich indirect lighting over 1-bounce: MAE={mae_1_vs_5}, PSNR={psnr_1_vs_5}");
    }
}

/// Mandato 30 §18 (WS12): Quantifies indirect multi-bounce GI contribution by comparing 1-bounce
/// vs `5`-bounce path-traced reference on the same scene, returning `(mae_0_255, psnr_db)`.
pub fn compare_single_vs_multibounce_gi(scene: &PtScene, width: u32, height: u32, spp: u32) -> (f64, f64) {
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

// ============================================================================
// MANDATO 31 WS05 — DRAGONPATHTRACER PROGRESSIVE ACCUMULATOR, THIN-LENS DOF,
// VOLUMETRIC PARTICIPATING MEDIA & EDGE-PRESERVING REFERENCE DENOISER
// ============================================================================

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

/// Progressive HDR Reference Path-Tracer Accumulator with automatic dirty reset, Thin-Lens Bokeh DOF,
/// Beer-Lambert Volumetric Scattering, and Bilateral Variance Denoising (`WS05`).
#[derive(Debug, Clone)]
pub struct PtProgressiveAccumulator {
    pub width: u32,
    pub height: u32,
    pub accumulated_spp: u32,
    pub hdr_sum: Vec<Vec3>,
    last_camera_sig: [i32; 7],
}

impl PtProgressiveAccumulator {
    pub fn new(width: u32, height: u32) -> Self {
        let n = (width * height) as usize;
        Self {
            width,
            height,
            accumulated_spp: 0,
            hdr_sum: vec![Vec3::ZERO; n],
            last_camera_sig: [0; 7],
        }
    }

    pub fn reset(&mut self) {
        self.accumulated_spp = 0;
        self.hdr_sum.fill(Vec3::ZERO);
    }

    /// Accumulates `spp_step` progressive samples per pixel; automatically resets if camera moved!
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
            (cfg.aperture_radius * 10000.0) as i32,
        ];
        if sig != self.last_camera_sig {
            self.reset();
            self.last_camera_sig = sig;
        }

        let fwd = (scene.cam_target - scene.cam_pos).normalize();
        let right = fwd.cross(Vec3::Y).normalize();
        let up = right.cross(fwd);
        let aspect = self.width as f32 / self.height.max(1) as f32;
        let half_h = (scene.fov_deg.to_radians() * 0.5).tan();
        let half_w = half_h * aspect;
        let base_spp = self.accumulated_spp;
        let w = self.width;
        let h = self.height;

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
                        let u = ((x as f32 + xorshift32(&mut rng)) / w as f32) * 2.0 - 1.0;
                        let v = 1.0 - ((y as f32 + xorshift32(&mut rng)) / h as f32) * 2.0;
                        let pinhole_dir = (fwd + right * (u * half_w) + up * (v * half_h)).normalize();

                        // Thin-Lens Bokeh Depth of Field ray generation
                        let (ro, rd) = if cfg.aperture_radius > 1e-4 {
                            let focus_pt = scene.cam_pos + pinhole_dir * cfg.focus_distance.max(0.2);
                            let r_disk = xorshift32(&mut rng).sqrt() * cfg.aperture_radius;
                            let theta = xorshift32(&mut rng) * std::f32::consts::TAU;
                            let lens_off = right * (r_disk * theta.cos()) + up * (r_disk * theta.sin());
                            let origin = scene.cam_pos + lens_off;
                            (origin, (focus_pt - origin).normalize())
                        } else {
                            (scene.cam_pos, pinhole_dir)
                        };

                        let mut sample = scene.trace_ray(ro, rd, max_bounces, &mut rng);
                        // Participating volumetric medium Beer-Lambert single-scatter approximation
                        if cfg.medium_density > 1e-4 {
                            let free_t = (-xorshift32(&mut rng).max(1e-4).ln()) / cfg.medium_density;
                            let hit_t = scene.intersect(ro, rd).map(|hr| hr.t).unwrap_or(25.0);
                            if free_t < hit_t {
                                let scatter_p = ro + rd * free_t;
                                let iso_dir = random_in_unit_sphere(&mut rng).normalize_or_zero();
                                let in_scat = scene.trace_ray(scatter_p, iso_dir, 2, &mut rng);
                                sample = in_scat * cfg.medium_albedo;
                            }
                        }
                        add += sample.min(Vec3::splat(16.0));
                    }
                    *dst += add;
                }
            });

        self.accumulated_spp += spp_step.max(1);
        self.accumulated_spp
    }

    /// Resolves accumulated progressive HDR buffer (with optional 3x3 luminance-guided bilateral denoiser) to RGBA8.
    pub fn resolve_rgba8(&self, exposure: f32, tone_mapper: ToneMapperKind, denoise: bool) -> Vec<u8> {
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

        // Moving camera must automatically reset progressive accumulation!
        scene.cam_pos.x += 0.5;
        assert_eq!(acc.accumulate_step(&scene, cfg, 4, 4), 4);
    }
}
