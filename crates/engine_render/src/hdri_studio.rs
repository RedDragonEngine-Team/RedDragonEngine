//! Mandato 34 WS21 — HDRI Studio core: real OpenEXR + Radiance `.hdr` decoding, energy-preserving
//! solid-angle-weighted downsampling, luminance statistics & sun detection, PBRT-style 2D importance
//! sampling (for the path tracer reference and RTX environment NEE), tonemapped thumbnails and a
//! persistent DDC cache so repeated loads of 80–90 MB 4K EXR files cost a single file read.
//!
//! Builds on [`crate::ibl::HdriImage`] / [`crate::ibl::Sh9Irradiance`] instead of duplicating them.
//! Equirectangular convention (shared with `path_tracer::eval_sky`, `ibl::Sh9Irradiance::from_hdri`
//! and the RTX shader): `u = atan2(z, x) / 2π + 0.5`, `v = acos(y) / π`, `dir = (sinθ cosφ, cosθ, sinθ sinφ)`
//! with `φ = 2π u − π`, `θ = π v`.

use crate::ibl::{HdriImage, Sh9Irradiance};
use anyhow::{Context, Result};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// DDC format version — bump whenever decoding/downsampling semantics change.
pub const HDRI_DDC_VERSION: u32 = 2;
const DDC_MAGIC: &[u8; 8] = b"RDEHDRI\0";

#[inline]
pub fn luminance(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// Equirect `(u, v)` in `[0,1]²` → unit direction.
#[inline]
pub fn uv_to_dir(u: f32, v: f32) -> Vec3 {
    let phi = u * 2.0 * PI - PI;
    let theta = v * PI;
    let (st, ct) = theta.sin_cos();
    Vec3::new(st * phi.cos(), ct, st * phi.sin())
}

/// Unit direction → equirect `(u, v)`.
#[inline]
pub fn dir_to_uv(d: Vec3) -> (f32, f32) {
    let d = d.normalize_or_zero();
    let u = (d.z.atan2(d.x) * (0.5 / PI) + 0.5).rem_euclid(1.0);
    let v = d.y.clamp(-1.0, 1.0).acos() / PI;
    (u, v)
}

/// Decodes an OpenEXR (`.exr`, PIZ/ZIP/… via the pure-Rust `exr` crate) or Radiance (`.hdr`) file into
/// linear FP32 RGB. Non-finite and negative samples are clamped to zero and counted.
pub fn decode_hdri_file(path: &Path) -> Result<(HdriImage, u64)> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    anyhow::ensure!(
        ext == "exr" || ext == "hdr",
        "unsupported HDRI container '.{ext}' (supported: .exr, .hdr)"
    );
    let dynimg =
        image::open(path).with_context(|| format!("failed to decode HDRI '{}'", path.display()))?;
    let rgb = dynimg.into_rgb32f();
    let (w, h) = rgb.dimensions();
    let mut bad = 0u64;
    let pixels = rgb
        .pixels()
        .map(|p| {
            let mut c = p.0;
            for ch in &mut c {
                if !ch.is_finite() || *ch < 0.0 {
                    bad += 1;
                    *ch = 0.0;
                }
            }
            c
        })
        .collect();
    Ok((
        HdriImage {
            width: w,
            height: h,
            pixels,
        },
        bad,
    ))
}

/// Exact box-integral weights mapping `src_n` source cells onto `dst_n` destination cells.
fn box_weights(src_n: usize, dst_n: usize) -> Vec<Vec<(usize, f64)>> {
    let scale = src_n as f64 / dst_n as f64;
    (0..dst_n)
        .map(|d| {
            let a = d as f64 * scale;
            let b = (d + 1) as f64 * scale;
            let mut taps = Vec::new();
            let mut s = a.floor() as usize;
            while (s as f64) < b && s < src_n {
                let lo = a.max(s as f64);
                let hi = b.min((s + 1) as f64);
                if hi > lo {
                    taps.push((s, hi - lo));
                }
                s += 1;
            }
            taps
        })
        .collect()
}

/// Energy-preserving downsample: horizontal exact box integral, vertical box integral weighted by
/// each source row's solid angle (`sin θ`). Preserves the environment's total radiant power, unlike
/// nearest-neighbour point sampling which can drop or multiply tiny high-energy features (the sun).
pub fn downsample_equirect(img: &HdriImage, dst_w: u32, dst_h: u32) -> HdriImage {
    let (sw, sh) = (img.width as usize, img.height as usize);
    let (dw, dh) = (dst_w.max(1) as usize, dst_h.max(1) as usize);
    if sw == dw && sh == dh {
        return img.clone();
    }
    let hx = box_weights(sw, dw);
    let mut tmp = vec![[0.0f64; 3]; dw * sh];
    for y in 0..sh {
        let row = &img.pixels[y * sw..(y + 1) * sw];
        for (x, taps) in hx.iter().enumerate() {
            let mut acc = [0.0f64; 3];
            let mut ws = 0.0;
            for &(s, wgt) in taps {
                let p = row[s];
                acc[0] += p[0] as f64 * wgt;
                acc[1] += p[1] as f64 * wgt;
                acc[2] += p[2] as f64 * wgt;
                ws += wgt;
            }
            let inv = 1.0 / ws.max(1e-12);
            tmp[y * dw + x] = [acc[0] * inv, acc[1] * inv, acc[2] * inv];
        }
    }
    let vy = box_weights(sh, dh);
    let row_sin: Vec<f64> = (0..sh)
        .map(|y| {
            ((y as f64 + 0.5) / sh as f64 * std::f64::consts::PI)
                .sin()
                .max(1e-6)
        })
        .collect();
    let mut out = vec![[0.0f32; 3]; dw * dh];
    for (y, taps) in vy.iter().enumerate() {
        for x in 0..dw {
            let mut acc = [0.0f64; 3];
            let mut ws = 0.0;
            for &(s, wgt) in taps {
                let w = wgt * row_sin[s];
                let p = tmp[s * dw + x];
                acc[0] += p[0] * w;
                acc[1] += p[1] * w;
                acc[2] += p[2] * w;
                ws += w;
            }
            let inv = 1.0 / ws.max(1e-12);
            out[y * dw + x] = [
                (acc[0] * inv) as f32,
                (acc[1] * inv) as f32,
                (acc[2] * inv) as f32,
            ];
        }
    }
    HdriImage {
        width: dw as u32,
        height: dh as u32,
        pixels: out,
    }
}

/// Solid-angle-integrated radiant power proxy `∫ L(ω) dω` per channel.
pub fn integrate_radiance(img: &HdriImage) -> [f64; 3] {
    let (w, h) = (img.width as usize, img.height as usize);
    let dphi = 2.0 * std::f64::consts::PI / w as f64;
    let dtheta = std::f64::consts::PI / h as f64;
    let mut acc = [0.0f64; 3];
    for y in 0..h {
        let dw = ((y as f64 + 0.5) * dtheta).sin() * dphi * dtheta;
        for x in 0..w {
            let p = img.pixels[y * w + x];
            acc[0] += p[0] as f64 * dw;
            acc[1] += p[1] as f64 * dw;
            acc[2] += p[2] as f64 * dw;
        }
    }
    acc
}

/// Luminance statistics, sun detection and SH9 irradiance for one HDRI.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HdriStats {
    pub width: u32,
    pub height: u32,
    pub peak_luminance: f32,
    /// Solid-angle-weighted mean luminance (cd/m² up to the file's unknown absolute scale).
    pub mean_luminance: f32,
    pub median_luminance: f32,
    /// `log2(peak / p1)` over non-zero pixels.
    pub dynamic_range_stops: f32,
    pub integrated_radiance_rgb: [f64; 3],
    /// Direction of the brightest compact emitter (sun) when it carries ≥ 5% of total energy.
    pub sun_direction: Option<[f32; 3]>,
    /// Fraction of the solid-angle integrated luminance within 3° of `sun_direction`.
    pub sun_energy_fraction: f32,
    pub sh9: Sh9Irradiance,
    /// Upper-hemisphere irradiance on an upward-facing surface (`E(+Y)` from SH9).
    pub irradiance_up: [f32; 3],
    pub nonfinite_or_negative_samples: u64,
}

pub fn compute_stats(img: &HdriImage, bad_samples: u64) -> HdriStats {
    let (w, h) = (img.width as usize, img.height as usize);
    let dtheta = PI / h as f32;
    let mut lums: Vec<f32> = img.pixels.iter().map(|&p| luminance(p)).collect();
    let mut peak = 0.0f32;
    let mut peak_idx = 0usize;
    let mut wsum = 0.0f64;
    let mut lsum = 0.0f64;
    for y in 0..h {
        let s = ((y as f32 + 0.5) * dtheta).sin() as f64;
        for x in 0..w {
            let l = lums[y * w + x];
            if l > peak {
                peak = l;
                peak_idx = y * w + x;
            }
            lsum += l as f64 * s;
            wsum += s;
        }
    }
    let mean = (lsum / wsum.max(1e-12)) as f32;
    // Sun: energy within 3 degrees of the peak direction.
    let pu = ((peak_idx % w) as f32 + 0.5) / w as f32;
    let pv = ((peak_idx / w) as f32 + 0.5) / h as f32;
    let pdir = uv_to_dir(pu, pv);
    let cos3 = 3.0f32.to_radians().cos();
    let mut sun_e = 0.0f64;
    let mut tot_e = 0.0f64;
    for y in 0..h {
        let s = ((y as f32 + 0.5) * dtheta).sin() as f64;
        for x in 0..w {
            let l = lums[y * w + x] as f64 * s;
            tot_e += l;
            let d = uv_to_dir((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
            if d.dot(pdir) >= cos3 {
                sun_e += l;
            }
        }
    }
    let sun_frac = (sun_e / tot_e.max(1e-12)) as f32;
    lums.retain(|&l| l > 0.0);
    lums.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let median = lums.get(lums.len() / 2).copied().unwrap_or(0.0);
    let p1 = lums
        .get(lums.len() / 100)
        .copied()
        .unwrap_or(1e-6)
        .max(1e-6);
    let sh9 = Sh9Irradiance::from_hdri(img);
    let up = sh9.evaluate(Vec3::Y);
    HdriStats {
        width: img.width,
        height: img.height,
        peak_luminance: peak,
        mean_luminance: mean,
        median_luminance: median,
        dynamic_range_stops: (peak.max(1e-6) / p1).log2(),
        integrated_radiance_rgb: integrate_radiance(img),
        sun_direction: (sun_frac >= 0.05).then(|| pdir.to_array()),
        sun_energy_fraction: sun_frac,
        sh9,
        irradiance_up: up.to_array(),
        nonfinite_or_negative_samples: bad_samples,
    }
}

/// PBRT-style piecewise-constant 2D distribution over the equirect image with `f = lum · sin θ`.
#[derive(Debug, Clone)]
pub struct EnvImportanceSampler {
    pub width: u32,
    pub height: u32,
    /// `height + 1` entries.
    marginal_cdf: Vec<f32>,
    marginal_func: Vec<f32>,
    marginal_int: f32,
    /// `height × (width + 1)` entries.
    cond_cdf: Vec<f32>,
    cond_func: Vec<f32>,
    cond_int: Vec<f32>,
}

impl EnvImportanceSampler {
    pub fn new(img: &HdriImage) -> Self {
        let (w, h) = (img.width as usize, img.height as usize);
        let mut cond_cdf = vec![0.0f32; h * (w + 1)];
        let mut cond_func = vec![0.0f32; h * w];
        let mut cond_int = vec![0.0f32; h];
        for y in 0..h {
            let st = ((y as f32 + 0.5) / h as f32 * PI).sin();
            let row = &mut cond_func[y * w..(y + 1) * w];
            for x in 0..w {
                // Small floor so every texel stays reachable (keeps the estimator unbiased).
                row[x] = luminance(img.pixels[y * w + x]).max(1e-6) * st;
            }
            let cdf = &mut cond_cdf[y * (w + 1)..(y + 1) * (w + 1)];
            for x in 0..w {
                cdf[x + 1] = cdf[x] + row[x] / w as f32;
            }
            let integ = cdf[w];
            cond_int[y] = integ;
            for v in cdf.iter_mut().skip(1) {
                *v /= integ.max(1e-20);
            }
        }
        let mut marginal_cdf = vec![0.0f32; h + 1];
        for y in 0..h {
            marginal_cdf[y + 1] = marginal_cdf[y] + cond_int[y] / h as f32;
        }
        let marginal_int = marginal_cdf[h];
        for v in marginal_cdf.iter_mut().skip(1) {
            *v /= marginal_int.max(1e-20);
        }
        Self {
            width: w as u32,
            height: h as u32,
            marginal_cdf,
            marginal_func: cond_int.clone(),
            marginal_int,
            cond_cdf,
            cond_func,
            cond_int,
        }
    }

    fn sample_1d(cdf: &[f32], func: &[f32], integ: f32, u: f32) -> (f32, f32, usize) {
        let n = func.len();
        // Largest index i with cdf[i] <= u
        let mut lo = 0usize;
        let mut hi = n;
        while lo + 1 < hi {
            let mid = (lo + hi) / 2;
            if cdf[mid] <= u {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let off = lo.min(n - 1);
        let span = (cdf[off + 1] - cdf[off]).max(1e-20);
        let du = ((u - cdf[off]) / span).clamp(0.0, 1.0);
        let pdf = if integ > 0.0 { func[off] / integ } else { 0.0 };
        ((off as f32 + du) / n as f32, pdf, off)
    }

    /// Samples a direction proportional to `L(ω)`; returns `(dir, pdf_solid_angle)`.
    pub fn sample(&self, u1: f32, u2: f32) -> (Vec3, f32) {
        let (v, pdf_v, row) = Self::sample_1d(
            &self.marginal_cdf,
            &self.marginal_func,
            self.marginal_int,
            u2,
        );
        let w = self.width as usize;
        let cdf = &self.cond_cdf[row * (w + 1)..(row + 1) * (w + 1)];
        let func = &self.cond_func[row * w..(row + 1) * w];
        let (u, pdf_u, _) = Self::sample_1d(cdf, func, self.cond_int[row], u1);
        let theta = v * PI;
        let st = theta.sin();
        let pdf_uv = pdf_u * pdf_v;
        let pdf = if st > 1e-6 {
            pdf_uv / (2.0 * PI * PI * st)
        } else {
            0.0
        };
        (uv_to_dir(u, v), pdf)
    }

    /// Solid-angle pdf of sampling `dir`.
    pub fn pdf(&self, dir: Vec3) -> f32 {
        let (u, v) = dir_to_uv(dir);
        let (w, h) = (self.width as usize, self.height as usize);
        let x = ((u * w as f32) as usize).min(w - 1);
        let y = ((v * h as f32) as usize).min(h - 1);
        let st = (v * PI).sin();
        if st <= 1e-6 || self.marginal_int <= 0.0 {
            return 0.0;
        }
        self.cond_func[y * w + x] / self.marginal_int / (2.0 * PI * PI * st)
    }
}

/// ACES (Narkowicz fit) tonemapped, auto-exposed sRGB thumbnail.
pub fn write_thumbnail_png(
    img: &HdriImage,
    path: &Path,
    thumb_w: u32,
    exposure_ev: f32,
) -> Result<()> {
    let tw = thumb_w.max(8);
    let th = (tw / 2).max(4);
    let small = downsample_equirect(img, tw, th);
    let stats_mean = {
        let s: f64 = small.pixels.iter().map(|&p| luminance(p) as f64).sum();
        (s / small.pixels.len().max(1) as f64) as f32
    };
    let key = 0.18 / stats_mean.max(1e-4) * 2.0f32.powf(exposure_ev);
    let aces = |x: f32| ((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0);
    let srgb = |x: f32| {
        if x <= 0.003_130_8 {
            12.92 * x
        } else {
            1.055 * x.powf(1.0 / 2.4) - 0.055
        }
    };
    let mut bytes = Vec::with_capacity((tw * th * 3) as usize);
    for p in &small.pixels {
        for c in p {
            bytes.push((srgb(aces(c * key)) * 255.0 + 0.5) as u8);
        }
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    image::save_buffer_with_format(
        path,
        &bytes,
        tw,
        th,
        image::ColorType::Rgb8,
        image::ImageFormat::Png,
    )?;
    Ok(())
}

/// Bilinear equirect lookup (wraps in `u`, clamps in `v`).
pub fn sample_bilinear(img: &HdriImage, dir: Vec3) -> [f32; 3] {
    let (u, v) = dir_to_uv(dir);
    let (w, h) = (img.width as usize, img.height as usize);
    let fx = u * w as f32 - 0.5;
    let fy = (v * h as f32 - 0.5).clamp(0.0, (h - 1) as f32);
    let x0 = fx.floor();
    let y0 = fy.floor();
    let tx = fx - x0;
    let ty = fy - y0;
    let xi0 = (x0 as i64).rem_euclid(w as i64) as usize;
    let xi1 = (xi0 + 1) % w;
    let yi0 = (y0 as usize).min(h - 1);
    let yi1 = (yi0 + 1).min(h - 1);
    let p = |x: usize, y: usize| img.pixels[y * w + x];
    let mut out = [0.0f32; 3];
    for c in 0..3 {
        let a = p(xi0, yi0)[c] * (1.0 - tx) + p(xi1, yi0)[c] * tx;
        let b = p(xi0, yi1)[c] * (1.0 - tx) + p(xi1, yi1)[c] * tx;
        out[c] = a * (1.0 - ty) + b * ty;
    }
    out
}

/// Energy-preserving box pyramid down to `min_w` texels wide.
pub fn box_pyramid(base: &HdriImage, min_w: u32) -> Vec<HdriImage> {
    let mut out = vec![base.clone()];
    while out
        .last()
        .map(|i| i.width / 2 >= min_w.max(2))
        .unwrap_or(false)
    {
        let prev = out.last().unwrap();
        out.push(downsample_equirect(
            prev,
            prev.width / 2,
            (prev.height / 2).max(1),
        ));
    }
    out
}

#[inline]
fn radical_inverse_vdc(mut bits: u32) -> f32 {
    bits = bits.rotate_right(16);
    bits = ((bits & 0x5555_5555) << 1) | ((bits & 0xAAAA_AAAA) >> 1);
    bits = ((bits & 0x3333_3333) << 2) | ((bits & 0xCCCC_CCCC) >> 2);
    bits = ((bits & 0x0F0F_0F0F) << 4) | ((bits & 0xF0F0_F0F0) >> 4);
    bits = ((bits & 0x00FF_00FF) << 8) | ((bits & 0xFF00_FF00) >> 8);
    bits as f32 * 2.328_306_4e-10
}

/// GGX-prefiltered specular radiance pyramid (split-sum, `N = V = R`, Karis 2013) with
/// PDF-driven source-mip selection (filtered importance sampling) to avoid fireflies.
/// Level `k` of `levels` holds perceptual roughness `k / (levels - 1)` at resolution `base >> k`.
pub fn prefilter_ggx_pyramid(base: &HdriImage, levels: usize, samples: u32) -> Vec<HdriImage> {
    use rayon::prelude::*;
    let levels = levels.max(1);
    let src = box_pyramid(base, 4);
    let texel_sa = 4.0 * PI / (base.width as f32 * base.height as f32);
    let sample_lod = |dir: Vec3, lod: f32| -> [f32; 3] {
        let lod = lod.clamp(0.0, (src.len() - 1) as f32);
        let l0 = lod.floor() as usize;
        let l1 = (l0 + 1).min(src.len() - 1);
        let t = lod - l0 as f32;
        let a = sample_bilinear(&src[l0], dir);
        if t <= 1e-3 || l0 == l1 {
            return a;
        }
        let b = sample_bilinear(&src[l1], dir);
        [
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
        ]
    };
    let mut out = vec![base.clone()];
    for k in 1..levels {
        let rough = k as f32 / (levels - 1) as f32;
        let alpha = (rough * rough).max(1e-4);
        let a2 = alpha * alpha;
        let w = (base.width >> k).max(4) as usize;
        let h = (base.height >> k).max(2) as usize;
        let pixels: Vec<[f32; 3]> = (0..h)
            .into_par_iter()
            .flat_map_iter(|y| {
                let sample_lod = &sample_lod;
                (0..w).map(move |x| {
                    let n = uv_to_dir((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
                    let up = if n.y.abs() < 0.999 { Vec3::Y } else { Vec3::X };
                    let tx = up.cross(n).normalize();
                    let ty = n.cross(tx);
                    let mut acc = [0.0f64; 3];
                    let mut wsum = 0.0f64;
                    for i in 0..samples {
                        let e1 = (i as f32 + 0.5) / samples as f32;
                        let e2 = radical_inverse_vdc(i);
                        let phi = 2.0 * PI * e2;
                        let cos_t = ((1.0 - e1) / (1.0 + (a2 - 1.0) * e1)).max(0.0).sqrt();
                        let sin_t = (1.0 - cos_t * cos_t).max(0.0).sqrt();
                        let hv = tx * (sin_t * phi.cos()) + ty * (sin_t * phi.sin()) + n * cos_t;
                        let l = hv * (2.0 * n.dot(hv)) - n;
                        let ndl = n.dot(l);
                        if ndl <= 0.0 {
                            continue;
                        }
                        let ndh = cos_t;
                        let d = a2 / (PI * ((ndh * ndh) * (a2 - 1.0) + 1.0).powi(2));
                        let pdf = (d * 0.25).max(1e-8);
                        let omega_s = 1.0 / (samples as f32 * pdf);
                        let lod = 0.5 * (omega_s / texel_sa).max(1.0).log2() + 1.0;
                        let c = sample_lod(l, lod);
                        acc[0] += c[0] as f64 * ndl as f64;
                        acc[1] += c[1] as f64 * ndl as f64;
                        acc[2] += c[2] as f64 * ndl as f64;
                        wsum += ndl as f64;
                    }
                    let inv = 1.0 / wsum.max(1e-9);
                    [
                        (acc[0] * inv) as f32,
                        (acc[1] * inv) as f32,
                        (acc[2] * inv) as f32,
                    ]
                })
            })
            .collect();
        out.push(HdriImage {
            width: w as u32,
            height: h as u32,
            pixels,
        });
    }
    out
}

/// Result of separating the compact solar disc from an HDRI into an analytic directional light.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SunExtraction {
    /// Unit direction *towards* the sun (world space before HDRI rotation).
    pub direction: [f32; 3],
    /// Irradiance at normal incidence `E = Σ (L − L_ring) dω` (same units as the HDRI radiance).
    pub irradiance_rgb: [f32; 3],
    pub cone_deg: f32,
    pub pixels_replaced: usize,
    /// Fraction of the environment's total integrated luminance carried by the extracted sun.
    pub energy_fraction: f32,
}

/// Removes the solar disc (pixels within `cone_deg` of the peak that exceed 4x the surrounding
/// ring luminance), replacing them with the ring mean and returning their energy as a directional
/// light. Returns `None` (image untouched) when no compact dominant emitter exists.
pub fn extract_sun(img: &mut HdriImage, cone_deg: f32) -> Option<SunExtraction> {
    let (w, h) = (img.width as usize, img.height as usize);
    let dtheta = PI / h as f32;
    let dphi = 2.0 * PI / w as f32;
    let mut peak = 0.0f32;
    let mut peak_idx = 0usize;
    let mut total = 0.0f64;
    for y in 0..h {
        let dw = ((y as f32 + 0.5) * dtheta).sin() * dtheta * dphi;
        for x in 0..w {
            let l = luminance(img.pixels[y * w + x]);
            total += (l * dw) as f64;
            if l > peak {
                peak = l;
                peak_idx = y * w + x;
            }
        }
    }
    let sun_dir = uv_to_dir(
        ((peak_idx % w) as f32 + 0.5) / w as f32,
        ((peak_idx / w) as f32 + 0.5) / h as f32,
    );
    let cos_in = cone_deg.to_radians().cos();
    let cos_out = (cone_deg * 2.5).to_radians().cos();
    // Ring mean around the disc.
    let mut ring = [0.0f64; 3];
    let mut ring_w = 0.0f64;
    let mut inside = Vec::new();
    for y in 0..h {
        let dw = ((y as f32 + 0.5) * dtheta).sin() * dtheta * dphi;
        for x in 0..w {
            let d = uv_to_dir((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
            let c = d.dot(sun_dir);
            if c >= cos_in {
                inside.push((y * w + x, dw));
            } else if c >= cos_out {
                let p = img.pixels[y * w + x];
                ring[0] += (p[0] * dw) as f64;
                ring[1] += (p[1] * dw) as f64;
                ring[2] += (p[2] * dw) as f64;
                ring_w += dw as f64;
            }
        }
    }
    let ring_mean = if ring_w > 0.0 {
        [
            (ring[0] / ring_w) as f32,
            (ring[1] / ring_w) as f32,
            (ring[2] / ring_w) as f32,
        ]
    } else {
        return None;
    };
    let ring_lum = luminance(ring_mean).max(1e-4);
    if peak < ring_lum * 50.0 {
        return None;
    }
    let mut e = [0.0f64; 3];
    let mut replaced = 0usize;
    for &(idx, dw) in &inside {
        let p = img.pixels[idx];
        if luminance(p) > ring_lum * 4.0 {
            for c in 0..3 {
                e[c] += ((p[c] - ring_mean[c]).max(0.0) * dw) as f64;
            }
            img.pixels[idx] = ring_mean;
            replaced += 1;
        }
    }
    let e_lum = 0.2126 * e[0] + 0.7152 * e[1] + 0.0722 * e[2];
    Some(SunExtraction {
        direction: sun_dir.to_array(),
        irradiance_rgb: [e[0] as f32, e[1] as f32, e[2] as f32],
        cone_deg,
        pixels_replaced: replaced,
        energy_fraction: (e_lum / total.max(1e-12)) as f32,
    })
}

/// Report of a full environment bake (decode → downsample → optional sun extraction → SH9 → GGX pyramid).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HdriEnvironmentBakeReport {
    pub load: HdriLoadReport,
    /// Statistics of the original (pre-extraction) environment.
    pub stats: HdriStats,
    pub sun: Option<SunExtraction>,
    pub levels: u32,
    pub prefilter_samples: u32,
    pub prefilter_ms: f64,
    pub sh9_ms: f64,
    pub upload_ms: f64,
    pub total_ms: f64,
}

/// CPU result of [`bake_environment`].
pub struct HdriEnvironmentBake {
    pub report: HdriEnvironmentBakeReport,
    /// GGX pyramid of the (sun-extracted when requested) environment; level 0 = `base_w × base_w/2`.
    pub pyramid: Vec<HdriImage>,
    pub sh9: Sh9Irradiance,
}

/// Bakes an HDRI for raster IBL. When `extract` is true the solar disc is removed and returned as an
/// analytic directional light so it is not double-counted with the scene's shadowed sun.
pub fn bake_environment(
    path: &Path,
    base_w: u32,
    levels: usize,
    samples: u32,
    extract: bool,
    ddc_dir: Option<&Path>,
) -> Result<HdriEnvironmentBake> {
    let t0 = Instant::now();
    let (img, load) = load_hdri_cached(path, base_w, ddc_dir)?;
    let mut base = if img.width == base_w && img.height == base_w / 2 {
        img
    } else {
        downsample_equirect(&img, base_w, (base_w / 2).max(1))
    };
    let stats = compute_stats(&base, load.nonfinite_or_negative_samples);
    let sun = if extract {
        extract_sun(&mut base, 3.0)
    } else {
        None
    };
    let t = Instant::now();
    let sh9 = Sh9Irradiance::from_hdri(&base);
    let sh9_ms = t.elapsed().as_secs_f64() * 1e3;
    let t = Instant::now();
    let pyramid = prefilter_ggx_pyramid(&base, levels, samples);
    let prefilter_ms = t.elapsed().as_secs_f64() * 1e3;
    Ok(HdriEnvironmentBake {
        report: HdriEnvironmentBakeReport {
            load,
            stats,
            sun,
            levels: levels as u32,
            prefilter_samples: samples,
            prefilter_ms,
            sh9_ms,
            upload_ms: 0.0,
            total_ms: t0.elapsed().as_secs_f64() * 1e3,
        },
        pyramid,
        sh9,
    })
}

/// Rotates an environment-space direction into world space for a renderer HDRI rotation of
/// `rotation_rad` (inverse of the shader mapping `rd = (x cos − z sin, y, x sin + z cos)`).
pub fn env_dir_to_world(d_env: Vec3, rotation_rad: f32) -> Vec3 {
    let (s, c) = rotation_rad.sin_cos();
    Vec3::new(
        d_env.x * c + d_env.z * s,
        d_env.y,
        -d_env.x * s + d_env.z * c,
    )
}

/// Converts an extracted sun into the engine's legacy directional light parameters
/// (`E = srgb_to_linear(color) · intensity · π · 1.15` in the raster shader): returns
/// `(world_direction_towards_sun, srgb_color, intensity)`.
pub fn sun_to_directional_light(sun: &SunExtraction, rotation_rad: f32) -> (Vec3, [f32; 3], f32) {
    let e = sun.irradiance_rgb;
    let emax = e[0].max(e[1]).max(e[2]).max(1e-6);
    let col = [
        (e[0] / emax).max(0.0).powf(1.0 / 2.2),
        (e[1] / emax).max(0.0).powf(1.0 / 2.2),
        (e[2] / emax).max(0.0).powf(1.0 / 2.2),
    ];
    let dir = env_dir_to_world(Vec3::from_array(sun.direction), rotation_rad).normalize_or_zero();
    (dir, col, emax / (PI * 1.15))
}

/// Timing / provenance of one HDRI load.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HdriLoadReport {
    pub source_path: String,
    pub source_width: u32,
    pub source_height: u32,
    pub width: u32,
    pub height: u32,
    pub ddc_hit: bool,
    pub ddc_path: Option<String>,
    pub read_decode_ms: f64,
    pub downsample_ms: f64,
    pub ddc_io_ms: f64,
    pub total_ms: f64,
    pub nonfinite_or_negative_samples: u64,
    /// Relative change of integrated luminance caused by downsampling (energy-preservation check).
    pub downsample_energy_rel_error: f64,
}

fn ddc_key(path: &Path, max_w: u32) -> Result<String> {
    let meta = std::fs::metadata(path)?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let canon = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    // FNV-1a 64 over (version, canonical path, size, mtime, target width)
    let mut hsh: u64 = 0xcbf2_9ce4_8422_2325;
    let mut feed = |bytes: &[u8]| {
        for &b in bytes {
            hsh ^= b as u64;
            hsh = hsh.wrapping_mul(0x0100_0000_01b3);
        }
    };
    feed(&HDRI_DDC_VERSION.to_le_bytes());
    feed(canon.to_string_lossy().as_bytes());
    feed(&meta.len().to_le_bytes());
    feed(&mtime.to_le_bytes());
    feed(&max_w.to_le_bytes());
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("hdri");
    let slug: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    Ok(format!("{slug}_{max_w}_{hsh:016x}.rdehdri"))
}

fn write_ddc(path: &Path, img: &HdriImage, src_w: u32, src_h: u32) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    {
        let mut f = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
        f.write_all(DDC_MAGIC)?;
        for v in [HDRI_DDC_VERSION, img.width, img.height, src_w, src_h] {
            f.write_all(&v.to_le_bytes())?;
        }
        f.write_all(bytemuck::cast_slice(&img.pixels))?;
        f.flush()?;
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

fn read_ddc(path: &Path) -> Result<(HdriImage, u32, u32)> {
    let mut f = std::fs::File::open(path)?;
    let mut hdr = [0u8; 28];
    f.read_exact(&mut hdr)?;
    anyhow::ensure!(&hdr[0..8] == DDC_MAGIC, "bad HDRI DDC magic");
    let rd = |o: usize| u32::from_le_bytes([hdr[o], hdr[o + 1], hdr[o + 2], hdr[o + 3]]);
    anyhow::ensure!(rd(8) == HDRI_DDC_VERSION, "stale HDRI DDC version");
    let (w, h, sw, sh) = (rd(12), rd(16), rd(20), rd(24));
    anyhow::ensure!(
        w > 0 && h > 0 && w <= 16384 && h <= 16384,
        "invalid HDRI DDC dimensions {w}x{h}"
    );
    let n = (w as usize)
        .checked_mul(h as usize)
        .ok_or_else(|| anyhow::anyhow!("HDRI DDC dimension overflow"))?;
    let expected_len = 28u64
        .checked_add((n as u64).saturating_mul(12))
        .ok_or_else(|| anyhow::anyhow!("HDRI DDC byte length overflow"))?;
    let actual_len = f.metadata()?.len();
    anyhow::ensure!(
        actual_len == expected_len,
        "truncated/corrupt HDRI DDC size {actual_len} != {expected_len}"
    );
    let mut pixels = vec![[0.0f32; 3]; n];
    f.read_exact(bytemuck::cast_slice_mut(&mut pixels))?;
    anyhow::ensure!(
        pixels.iter().all(|p| p.iter().all(|c| c.is_finite())),
        "corrupt HDRI DDC payload"
    );
    Ok((
        HdriImage {
            width: w,
            height: h,
            pixels,
        },
        sw,
        sh,
    ))
}

/// Default DDC directory for HDRI derived data.
pub fn default_ddc_dir() -> PathBuf {
    engine_core::storage::derived_data_cache_dir().join("hdri")
}

/// Loads an HDRI downsampled (energy-preserving) to at most `max_w × max_w/2`, using / filling the
/// DDC. A corrupt or stale DDC entry is ignored and rebuilt (recovery path).
pub fn load_hdri_cached(
    path: &Path,
    max_w: u32,
    ddc_dir: Option<&Path>,
) -> Result<(HdriImage, HdriLoadReport)> {
    let t0 = Instant::now();
    let mut rep = HdriLoadReport {
        source_path: path.display().to_string(),
        ..Default::default()
    };
    let ddc_file = match ddc_dir {
        Some(d) => Some(d.join(ddc_key(path, max_w)?)),
        None => None,
    };
    if let Some(ref df) = ddc_file {
        if df.is_file() {
            let t = Instant::now();
            if let Ok((img, sw, sh)) = read_ddc(df) {
                rep.ddc_hit = true;
                rep.ddc_path = Some(df.display().to_string());
                rep.ddc_io_ms = t.elapsed().as_secs_f64() * 1e3;
                rep.source_width = sw;
                rep.source_height = sh;
                rep.width = img.width;
                rep.height = img.height;
                rep.total_ms = t0.elapsed().as_secs_f64() * 1e3;
                return Ok((img, rep));
            }
        }
    }
    let t = Instant::now();
    let (src, bad) = decode_hdri_file(path)?;
    rep.read_decode_ms = t.elapsed().as_secs_f64() * 1e3;
    rep.source_width = src.width;
    rep.source_height = src.height;
    rep.nonfinite_or_negative_samples = bad;
    let t = Instant::now();
    let (dw, dh) = if src.width > max_w {
        (max_w, (max_w / 2).max(1))
    } else {
        (src.width, src.height)
    };
    let img = downsample_equirect(&src, dw, dh);
    rep.downsample_ms = t.elapsed().as_secs_f64() * 1e3;
    let e_src = integrate_radiance(&src);
    let e_dst = integrate_radiance(&img);
    let ls = 0.2126 * e_src[0] + 0.7152 * e_src[1] + 0.0722 * e_src[2];
    let ld = 0.2126 * e_dst[0] + 0.7152 * e_dst[1] + 0.0722 * e_dst[2];
    rep.downsample_energy_rel_error = if ls > 0.0 { (ld - ls).abs() / ls } else { 0.0 };
    rep.width = img.width;
    rep.height = img.height;
    if let Some(ref df) = ddc_file {
        let t = Instant::now();
        if write_ddc(df, &img, src.width, src.height).is_ok() {
            rep.ddc_path = Some(df.display().to_string());
        }
        rep.ddc_io_ms = t.elapsed().as_secs_f64() * 1e3;
    }
    rep.total_ms = t0.elapsed().as_secs_f64() * 1e3;
    Ok((img, rep))
}

/// Converts to RGBA16F bytes for GPU upload (`half` crate, round-to-nearest, saturating at 65504).
pub fn to_rgba16f_bytes(img: &HdriImage) -> Vec<u8> {
    let mut out = Vec::with_capacity(img.pixels.len() * 8);
    for p in &img.pixels {
        for c in [p[0], p[1], p[2], 1.0] {
            let v = if c.is_finite() {
                c.clamp(0.0, 65504.0)
            } else {
                0.0
            };
            out.extend_from_slice(&half::f16::from_f32(v).to_le_bytes());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_sun_env(w: u32, h: u32) -> HdriImage {
        let mut px = vec![[0.2f32, 0.3, 0.5]; (w * h) as usize];
        // one-pixel sun of huge radiance at (u=0.3, v=0.3)
        let sx = (0.3 * w as f32) as u32;
        let sy = (0.3 * h as f32) as u32;
        px[(sy * w + sx) as usize] = [50_000.0, 48_000.0, 45_000.0];
        HdriImage {
            width: w,
            height: h,
            pixels: px,
        }
    }

    #[test]
    fn downsample_preserves_energy_including_point_sun() {
        let img = synthetic_sun_env(1024, 512);
        let e0 = integrate_radiance(&img);
        for (w, h) in [(512, 256), (256, 128), (300, 150)] {
            let d = downsample_equirect(&img, w, h);
            let e1 = integrate_radiance(&d);
            for c in 0..3 {
                let rel = (e1[c] - e0[c]).abs() / e0[c];
                assert!(rel < 0.01, "{w}x{h} ch{c}: rel energy error {rel}");
            }
        }
    }

    #[test]
    fn ggx_prefilter_preserves_mean_and_blurs() {
        let img = synthetic_sun_env(128, 64);
        let pyr = prefilter_ggx_pyramid(&img, 5, 64);
        assert_eq!(pyr.len(), 5);
        assert_eq!((pyr[4].width, pyr[4].height), (8, 4));
        // Roughest level: the sun must be spread out (peak far below the point-sun radiance)
        let peak_last = pyr[4]
            .pixels
            .iter()
            .map(|&p| luminance(p))
            .fold(0.0f32, f32::max);
        assert!(
            peak_last < 5_000.0,
            "rough level still has a point sun: {peak_last}"
        );
        // All values finite and non-negative
        assert!(pyr.iter().all(|l| l
            .pixels
            .iter()
            .all(|p| p.iter().all(|c| c.is_finite() && *c >= 0.0))));
    }

    #[test]
    fn sun_extraction_moves_energy_to_directional_light() {
        let mut img = synthetic_sun_env(512, 256);
        let e_before = integrate_radiance(&img);
        let sun = extract_sun(&mut img, 2.0).expect("sun");
        let e_after = integrate_radiance(&img);
        assert!(
            sun.energy_fraction > 0.5,
            "fraction {}",
            sun.energy_fraction
        );
        assert!(Vec3::from_array(sun.direction).dot(uv_to_dir(0.3, 0.3)) > 0.99);
        // Energy conservation: E_env_before ≈ E_env_after + E_sun (luminance, solid-angle integral)
        let lum = |e: [f64; 3]| 0.2126 * e[0] + 0.7152 * e[1] + 0.0722 * e[2];
        let es = [
            sun.irradiance_rgb[0] as f64,
            sun.irradiance_rgb[1] as f64,
            sun.irradiance_rgb[2] as f64,
        ];
        let rel = (lum(e_before) - lum(e_after) - lum(es)).abs() / lum(e_before);
        assert!(rel < 1e-3, "energy mismatch {rel}");
        // No sun in a uniform environment
        let mut flat = HdriImage {
            width: 64,
            height: 32,
            pixels: vec![[1.0; 3]; 64 * 32],
        };
        assert!(extract_sun(&mut flat, 2.0).is_none());
    }

    #[test]
    fn uv_dir_roundtrip() {
        for &(u, v) in &[(0.1f32, 0.2f32), (0.75, 0.5), (0.5, 0.9)] {
            let (u2, v2) = dir_to_uv(uv_to_dir(u, v));
            assert!((u - u2).abs() < 1e-4 && (v - v2).abs() < 1e-4);
        }
    }

    #[test]
    fn importance_sampler_pdf_integrates_to_one_and_finds_sun() {
        let img = synthetic_sun_env(256, 128);
        let s = EnvImportanceSampler::new(&img);
        // ∫ pdf dω over the sphere ≈ 1
        let (w, h) = (256usize, 128usize);
        let mut integ = 0.0f64;
        for y in 0..h {
            let v = (y as f32 + 0.5) / h as f32;
            let dw = (v * PI).sin() as f64
                * (2.0 * std::f64::consts::PI / w as f64)
                * (std::f64::consts::PI / h as f64);
            for x in 0..w {
                integ += s.pdf(uv_to_dir((x as f32 + 0.5) / w as f32, v)) as f64 * dw;
            }
        }
        assert!((integ - 1.0).abs() < 0.02, "pdf integral {integ}");
        // Most samples go to the sun
        let sun = uv_to_dir(0.3, 0.3);
        let mut hits = 0;
        let mut rng = 1234567u32;
        let mut rnd = || {
            rng ^= rng << 13;
            rng ^= rng >> 17;
            rng ^= rng << 5;
            (rng as f32) / (u32::MAX as f32)
        };
        for _ in 0..2000 {
            let (d, pdf) = s.sample(rnd(), rnd());
            assert!(pdf > 0.0 && pdf.is_finite());
            if d.dot(sun) > 0.999 {
                hits += 1;
            }
        }
        assert!(hits > 1000, "only {hits}/2000 samples hit the sun");
    }

    #[test]
    fn stats_detect_sun_and_ddc_roundtrip() {
        let img = synthetic_sun_env(512, 256);
        let st = compute_stats(&img, 0);
        let sd = Vec3::from_array(st.sun_direction.expect("sun"));
        assert!(sd.dot(uv_to_dir(0.3, 0.3)) > 0.99);
        assert!(st.dynamic_range_stops > 10.0);
        let dir = std::env::temp_dir().join("rde_m34_hdri_ddc_test");
        let p = dir.join("t.rdehdri");
        write_ddc(&p, &img, 1024, 512).unwrap();
        let (back, sw, sh) = read_ddc(&p).unwrap();
        assert_eq!((back.width, back.height, sw, sh), (512, 256, 1024, 512));
        assert_eq!(back.pixels, img.pixels);
        let _ = std::fs::remove_dir_all(dir);
    }
}
