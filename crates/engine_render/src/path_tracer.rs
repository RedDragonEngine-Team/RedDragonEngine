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
}

#[derive(Debug, Clone)]
pub struct PtScene {
    pub name: String,
    pub primitives: Vec<PtPrimitive>,
    pub sky_zenith: Vec3,
    pub sky_horizon: Vec3,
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
            }
        }
        best
    }

    fn trace_ray(&self, mut ro: Vec3, mut rd: Vec3, max_bounces: u32, rng: &mut u32) -> Vec3 {
        let mut radiance = Vec3::ZERO;
        let mut throughput = Vec3::ONE;
        for bounce in 0..max_bounces {
            let Some(hit) = self.intersect(ro, rd) else {
                let t = (rd.y * 0.5 + 0.5).clamp(0.0, 1.0);
                let sky = self.sky_horizon.lerp(self.sky_zenith, t);
                radiance += throughput * sky;
                break;
            };
            radiance += throughput * hit.mat.emissive;

            // Russian roulette after bounce 2
            if bounce >= 2 {
                let p = throughput.max_element().clamp(0.05, 0.95);
                if xorshift32(rng) > p {
                    break;
                }
                throughput /= p;
            }

            if hit.mat.transmission > 0.5 {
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
                let spec_prob = (hit.mat.metallic + fresnel.max_element() * (1.0 - hit.mat.metallic))
                    .clamp(0.04, 0.98);
                if xorshift32(rng) < spec_prob {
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
                    let kd = (Vec3::ONE - fresnel) * (1.0 - hit.mat.metallic);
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
        cam_pos: Vec3::new(0.0, 1.85, 6.2),
        cam_target: Vec3::new(0.0, 1.45, 0.0),
        fov_deg: 40.0,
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
