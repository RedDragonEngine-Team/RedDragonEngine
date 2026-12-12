//! Perceptual Image Quality Metrics (PSNR & SSIM) for Automated Visual Regression
//! and A/B Quality Comparison (`engine_render::image_metrics`).

/// Computes Peak Signal-to-Noise Ratio (dB) between two RGBA8 buffers of identical dimensions.
/// Returns `f32::INFINITY` if the images are bit-identical.
pub fn compute_psnr_rgba8(a: &[u8], b: &[u8]) -> f32 {
    let n = a.len().min(b.len());
    if n < 4 {
        return 0.0;
    }
    let mut sq_sum = 0.0f64;
    let mut count = 0usize;
    for (pa, pb) in a.chunks_exact(4).zip(b.chunks_exact(4)) {
        for c in 0..3 {
            let d = pa[c] as f64 - pb[c] as f64;
            sq_sum += d * d;
            count += 1;
        }
    }
    if count == 0 {
        return 0.0;
    }
    let mse = sq_sum / count as f64;
    if mse <= 1e-12 {
        return f32::INFINITY;
    }
    (10.0 * ((255.0 * 255.0) / mse).log10()) as f32
}

/// Computes global Structural Similarity Index (SSIM in `0.0..=1.0`) over luma of two RGBA8 images.
pub fn compute_ssim_rgba8(a: &[u8], b: &[u8]) -> f32 {
    let luma = |px: &[u8]| -> f64 {
        0.2126 * px[0] as f64 + 0.7152 * px[1] as f64 + 0.0722 * px[2] as f64
    };
    let n = a.chunks_exact(4).len().min(b.chunks_exact(4).len());
    if n == 0 {
        return 0.0;
    }
    let mut mu_x = 0.0;
    let mut mu_y = 0.0;
    for (pa, pb) in a.chunks_exact(4).zip(b.chunks_exact(4)) {
        mu_x += luma(pa);
        mu_y += luma(pb);
    }
    mu_x /= n as f64;
    mu_y /= n as f64;

    let mut var_x = 0.0;
    let mut var_y = 0.0;
    let mut cov_xy = 0.0;
    for (pa, pb) in a.chunks_exact(4).zip(b.chunks_exact(4)) {
        let dx = luma(pa) - mu_x;
        let dy = luma(pb) - mu_y;
        var_x += dx * dx;
        var_y += dy * dy;
        cov_xy += dx * dy;
    }
    let denom_n = (n.max(2) - 1) as f64;
    var_x /= denom_n;
    var_y /= denom_n;
    cov_xy /= denom_n;

    let c1 = (0.01 * 255.0) * (0.01 * 255.0);
    let c2 = (0.03 * 255.0) * (0.03 * 255.0);
    let num = (2.0 * mu_x * mu_y + c1) * (2.0 * cov_xy + c2);
    let den = (mu_x * mu_x + mu_y * mu_y + c1) * (var_x + var_y + c2);
    if den <= 1e-12 {
        1.0
    } else {
        (num / den).clamp(0.0, 1.0) as f32
    }
}

// ============================================================================
// Mandato 48 WS28 — Quantitative HDR validation (real-time vs Path Tracer reference)
// ============================================================================

use serde::{Deserialize, Serialize};

#[inline]
fn lum(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// Box-filter downsample of a scene-linear image by an integer `factor` (energy preserving).
pub fn box_downsample(src: &[[f32; 3]], w: u32, h: u32, factor: u32) -> (Vec<[f32; 3]>, u32, u32) {
    let f = factor.max(1);
    let (nw, nh) = (w / f, h / f);
    let mut out = vec![[0.0f32; 3]; (nw * nh) as usize];
    for y in 0..nh {
        for x in 0..nw {
            let mut acc = [0.0f64; 3];
            for dy in 0..f {
                for dx in 0..f {
                    let p = src[((y * f + dy) * w + x * f + dx) as usize];
                    for k in 0..3 {
                        acc[k] += f64::from(p[k]);
                    }
                }
            }
            let inv = 1.0 / f64::from(f * f);
            out[(y * nw + x) as usize] = [(acc[0] * inv) as f32, (acc[1] * inv) as f32, (acc[2] * inv) as f32];
        }
    }
    (out, nw, nh)
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct RegionStat {
    pub x: u32,
    pub y: u32,
    pub ref_mean_luma: f32,
    pub bias_pct: f32,
    pub rel_rmse: f32,
}

/// Physical + perceptual comparison of a test image against a reference (both scene-linear HDR, same size).
/// SSIM/PSNR alone never certify physical correctness, so absolute/relative radiometric errors are reported too.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HdrComparison {
    pub width: u32,
    pub height: u32,
    pub mean_test_luma: f32,
    pub mean_ref_luma: f32,
    /// Signed total-energy error `(test - ref) / ref` in percent.
    pub bias_pct: f32,
    pub rmse: f32,
    /// `rmse / mean_ref_luma`.
    pub rel_rmse: f32,
    /// Mean absolute relative luminance error over pixels with `ref > 2%` of the mean.
    pub mape_pct: f32,
    /// RMS of `log2(test/ref)` (exposure-stops error) over the same pixels.
    pub ev_rms: f32,
    /// Mean absolute difference of the chromaticity vectors `rgb / luma` (0 = identical hue/saturation).
    pub chroma_error: f32,
    pub psnr_tonemapped_db: f32,
    /// Mean of 8x8-windowed SSIM on the tonemapped luma.
    pub ssim_windowed: f32,
    /// 3 x 3 regional breakdown (row-major).
    pub regions: Vec<RegionStat>,
}

fn tonemap_luma_u8(c: [f32; 3], exposure: f32) -> [u8; 4] {
    crate::light_transport::display_transform_once(
        glam::Vec3::new(c[0], c[1], c[2]),
        exposure,
        crate::color_grading::ToneMapperKind::AgX,
    )
}

pub fn compare_hdr_linear(test: &[[f32; 3]], reference: &[[f32; 3]], w: u32, h: u32, exposure: f32) -> HdrComparison {
    let n = (w * h) as usize;
    assert!(test.len() >= n && reference.len() >= n);
    let (mut st, mut sr, mut se2) = (0.0f64, 0.0f64, 0.0f64);
    for i in 0..n {
        let (a, b) = (lum(test[i]) as f64, lum(reference[i]) as f64);
        st += a;
        sr += b;
        se2 += (a - b) * (a - b);
    }
    let (mt, mr) = ((st / n as f64) as f32, (sr / n as f64) as f32);
    let rmse = (se2 / n as f64).sqrt() as f32;
    let thr = (mr * 0.02).max(1e-6);
    let (mut mape, mut ev2, mut chroma, mut cnt) = (0.0f64, 0.0f64, 0.0f64, 0u64);
    for i in 0..n {
        let (a, b) = (lum(test[i]), lum(reference[i]));
        if b > thr {
            mape += f64::from(((a - b) / b).abs());
            let r = (a.max(1e-6) / b).log2();
            ev2 += f64::from(r * r);
            if a > 1e-6 {
                let (ca, cb) = (
                    [test[i][0] / a, test[i][1] / a, test[i][2] / a],
                    [reference[i][0] / b, reference[i][1] / b, reference[i][2] / b],
                );
                chroma += f64::from((ca[0] - cb[0]).abs() + (ca[1] - cb[1]).abs() + (ca[2] - cb[2]).abs()) / 3.0;
            }
            cnt += 1;
        }
    }
    let cnt_f = cnt.max(1) as f64;
    // Tonemapped LDR metrics.
    let mut ra = vec![0u8; n * 4];
    let mut rb = vec![0u8; n * 4];
    for i in 0..n {
        ra[i * 4..i * 4 + 4].copy_from_slice(&tonemap_luma_u8(test[i], exposure));
        rb[i * 4..i * 4 + 4].copy_from_slice(&tonemap_luma_u8(reference[i], exposure));
    }
    let psnr = compute_psnr_rgba8(&ra, &rb);
    let ssim = windowed_ssim_rgba8(&ra, &rb, w, h, 8);
    // 3x3 regions.
    let mut regions = Vec::with_capacity(9);
    for ry in 0..3u32 {
        for rx in 0..3u32 {
            let (x0, x1, y0, y1) = (rx * w / 3, (rx + 1) * w / 3, ry * h / 3, (ry + 1) * h / 3);
            let (mut a, mut b, mut e2, mut c) = (0.0f64, 0.0f64, 0.0f64, 0u64);
            for y in y0..y1 {
                for x in x0..x1 {
                    let i = (y * w + x) as usize;
                    let (la, lb) = (lum(test[i]) as f64, lum(reference[i]) as f64);
                    a += la;
                    b += lb;
                    e2 += (la - lb) * (la - lb);
                    c += 1;
                }
            }
            let c = c.max(1) as f64;
            let (ma, mb) = (a / c, b / c);
            regions.push(RegionStat {
                x: rx,
                y: ry,
                ref_mean_luma: mb as f32,
                bias_pct: if mb > 1e-9 { (100.0 * (ma - mb) / mb) as f32 } else { 0.0 },
                rel_rmse: if mb > 1e-9 { ((e2 / c).sqrt() / mb) as f32 } else { 0.0 },
            });
        }
    }
    HdrComparison {
        width: w,
        height: h,
        mean_test_luma: mt,
        mean_ref_luma: mr,
        bias_pct: if mr > 1e-9 { 100.0 * (mt - mr) / mr } else { 0.0 },
        rmse,
        rel_rmse: if mr > 1e-9 { rmse / mr } else { 0.0 },
        mape_pct: (100.0 * mape / cnt_f) as f32,
        ev_rms: (ev2 / cnt_f).sqrt() as f32,
        chroma_error: (chroma / cnt_f) as f32,
        psnr_tonemapped_db: psnr,
        ssim_windowed: ssim,
        regions,
    }
}

/// Mean SSIM over non-overlapping `win x win` windows of the luma of two RGBA8 images.
pub fn windowed_ssim_rgba8(a: &[u8], b: &[u8], w: u32, h: u32, win: u32) -> f32 {
    let (nx, ny) = (w / win, h / win);
    if nx == 0 || ny == 0 {
        return compute_ssim_rgba8(a, b);
    }
    let mut acc = 0.0f64;
    for wy in 0..ny {
        for wx in 0..nx {
            let mut wa = Vec::with_capacity((win * win * 4) as usize);
            let mut wb = Vec::with_capacity((win * win * 4) as usize);
            for dy in 0..win {
                for dx in 0..win {
                    let i = (((wy * win + dy) * w + wx * win + dx) * 4) as usize;
                    wa.extend_from_slice(&a[i..i + 4]);
                    wb.extend_from_slice(&b[i..i + 4]);
                }
            }
            acc += f64::from(compute_ssim_rgba8(&wa, &wb));
        }
    }
    (acc / f64::from(nx * ny)) as f32
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeatmapKind {
    /// `|test - ref|` luminance, normalised to the reference mean x 1.0.
    Absolute,
    /// Signed relative error: blue = test too dark, red = test too bright (+-100%).
    SignedRelative,
}

pub fn error_heatmap_rgba8(test: &[[f32; 3]], reference: &[[f32; 3]], kind: HeatmapKind) -> Vec<u8> {
    let n = test.len().min(reference.len());
    let mean_ref = (reference.iter().take(n).map(|c| lum(*c) as f64).sum::<f64>() / n.max(1) as f64) as f32;
    let mut out = vec![255u8; n * 4];
    for i in 0..n {
        let (a, b) = (lum(test[i]), lum(reference[i]));
        let (r, g, bl) = match kind {
            HeatmapKind::Absolute => {
                let t = ((a - b).abs() / mean_ref.max(1e-6)).clamp(0.0, 1.0);
                (t, t * 0.5, 1.0 - t)
            }
            HeatmapKind::SignedRelative => {
                let rel = if b > mean_ref * 0.02 { ((a - b) / b).clamp(-1.0, 1.0) } else { 0.0 };
                let m = rel.abs();
                if rel >= 0.0 { (1.0, 1.0 - m, 1.0 - m) } else { (1.0 - m, 1.0 - m, 1.0) }
            }
        };
        out[i * 4] = (r * 255.0) as u8;
        out[i * 4 + 1] = (g * 255.0) as u8;
        out[i * 4 + 2] = (bl * 255.0) as u8;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hdr_comparison_reports_bias_chroma_regions_and_identity() {
        let (w, h) = (24u32, 24u32);
        let reference: Vec<[f32; 3]> = (0..w * h).map(|i| { let v = 0.2 + (i % w) as f32 * 0.05; [v, v * 0.8, v * 0.5] }).collect();
        let same = compare_hdr_linear(&reference, &reference, w, h, 1.0);
        assert!(same.rmse < 1e-9 && same.bias_pct.abs() < 1e-6 && same.chroma_error < 1e-6);
        assert!((same.ssim_windowed - 1.0).abs() < 1e-4);
        assert_eq!(same.regions.len(), 9);
        let darker: Vec<[f32; 3]> = reference.iter().map(|c| [c[0] * 0.8, c[1] * 0.8, c[2] * 0.8]).collect();
        let d = compare_hdr_linear(&darker, &reference, w, h, 1.0);
        assert!((d.bias_pct + 20.0).abs() < 0.01, "bias {}", d.bias_pct);
        assert!((d.mape_pct - 20.0).abs() < 0.1);
        assert!(d.chroma_error < 1e-4, "uniform scaling must not change chromaticity");
        assert!((d.ev_rms - (0.8f32).log2().abs()).abs() < 0.01);
        let tinted: Vec<[f32; 3]> = reference.iter().map(|c| [c[0] * 1.3, c[1], c[2] * 0.7]).collect();
        assert!(compare_hdr_linear(&tinted, &reference, w, h, 1.0).chroma_error > 0.05);
        let (ds, dw, dh) = box_downsample(&reference, w, h, 4);
        assert_eq!((dw, dh, ds.len()), (6, 6, 36));
        let m_full: f32 = reference.iter().map(|c| c[0]).sum::<f32>() / reference.len() as f32;
        let m_ds: f32 = ds.iter().map(|c| c[0]).sum::<f32>() / ds.len() as f32;
        assert!((m_full - m_ds).abs() < 1e-4, "box downsample must conserve energy");
        assert_eq!(error_heatmap_rgba8(&darker, &reference, HeatmapKind::SignedRelative).len(), (w * h * 4) as usize);
    }

    #[test]
    fn test_psnr_and_ssim_metrics() {
        let img_a = vec![128u8, 128, 128, 255, 64, 96, 180, 255];
        let mut img_b = img_a.clone();
        assert!(compute_psnr_rgba8(&img_a, &img_b).is_infinite());
        assert!((compute_ssim_rgba8(&img_a, &img_b) - 1.0).abs() < 1e-5);

        img_b[0] = 140;
        let psnr = compute_psnr_rgba8(&img_a, &img_b);
        let ssim = compute_ssim_rgba8(&img_a, &img_b);
        assert!(psnr > 25.0 && psnr < 50.0);
        assert!(ssim > 0.8 && ssim < 1.0);
    }
}
