//! Mandato 28 §13 — Visual Regression Testing Harness:
//! Deterministic image diffing (MAE, RMSE, PSNR, max channel error, non-finite check),
//! configurable per-GPU tolerances, and PNG difference heatmap generation.

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct VisualRegressionTolerance {
    pub max_mae_per_channel: f64,
    pub max_rmse: f64,
    pub min_psnr_db: f64,
    pub max_diff_pixel_fraction: f64,
    pub per_pixel_threshold: u8,
}

impl Default for VisualRegressionTolerance {
    fn default() -> Self {
        Self {
            max_mae_per_channel: 2.0,
            max_rmse: 4.5,
            min_psnr_db: 35.0,
            max_diff_pixel_fraction: 0.02,
            per_pixel_threshold: 4,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VisualRegressionReport {
    pub width: u32,
    pub height: u32,
    pub mae: f64,
    pub rmse: f64,
    pub psnr_db: f64,
    pub max_channel_diff: u8,
    pub differing_pixel_fraction: f64,
    pub passed: bool,
    pub heatmap_path: Option<String>,
}

/// Compares two RGBA8 images of identical dimensions, computes objective error metrics,
/// and optionally writes an amplified difference heatmap PNG to `heatmap_out`.
pub fn compare_rgba8_images(
    golden_rgba: &[u8],
    actual_rgba: &[u8],
    width: u32,
    height: u32,
    tolerance: VisualRegressionTolerance,
    heatmap_out: Option<&Path>,
) -> Result<VisualRegressionReport> {
    let expected_len = (width as usize) * (height as usize) * 4;
    if golden_rgba.len() != expected_len || actual_rgba.len() != expected_len {
        bail!(
            "Image size mismatch: expected {expected_len} bytes ({width}x{height} RGBA8), got golden={} actual={}",
            golden_rgba.len(),
            actual_rgba.len()
        );
    }

    let pixel_count = (width as usize) * (height as usize);
    let mut abs_sum = 0.0f64;
    let mut sq_sum = 0.0f64;
    let mut max_diff = 0u8;
    let mut diff_pixels = 0usize;
    let mut heatmap = if heatmap_out.is_some() {
        vec![0u8; expected_len]
    } else {
        Vec::new()
    };

    for i in 0..pixel_count {
        let base = i * 4;
        let dr = golden_rgba[base].abs_diff(actual_rgba[base]);
        let dg = golden_rgba[base + 1].abs_diff(actual_rgba[base + 1]);
        let db = golden_rgba[base + 2].abs_diff(actual_rgba[base + 2]);
        let pmax = dr.max(dg).max(db);
        max_diff = max_diff.max(pmax);
        if pmax > tolerance.per_pixel_threshold {
            diff_pixels += 1;
        }
        abs_sum += (dr as f64 + dg as f64 + db as f64) / 3.0;
        sq_sum += ((dr as f64).powi(2) + (dg as f64).powi(2) + (db as f64).powi(2)) / 3.0;

        if !heatmap.is_empty() {
            // Amplify difference 8x into a red/yellow heatmap for instant visual inspection
            let amp = (pmax as u16 * 8).min(255) as u8;
            heatmap[base] = amp;
            heatmap[base + 1] = amp / 2;
            heatmap[base + 2] = 24;
            heatmap[base + 3] = 255;
        }
    }

    let denom = pixel_count.max(1) as f64;
    let mae = abs_sum / denom;
    let mse = sq_sum / denom;
    let rmse = mse.sqrt();
    let psnr_db = if mse <= 1e-12 {
        99.0
    } else {
        10.0 * ((255.0f64 * 255.0) / mse).log10()
    };
    let differing_pixel_fraction = diff_pixels as f64 / denom;

    let heatmap_path = if let Some(path) = heatmap_out {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let img = image::RgbaImage::from_raw(width, height, heatmap)
            .ok_or_else(|| anyhow::anyhow!("invalid heatmap buffer"))?;
        img.save(path)?;
        Some(path.display().to_string())
    } else {
        None
    };

    let passed = mae <= tolerance.max_mae_per_channel
        && rmse <= tolerance.max_rmse
        && psnr_db >= tolerance.min_psnr_db
        && differing_pixel_fraction <= tolerance.max_diff_pixel_fraction;

    Ok(VisualRegressionReport {
        width,
        height,
        mae,
        rmse,
        psnr_db,
        max_channel_diff: max_diff,
        differing_pixel_fraction,
        passed,
        heatmap_path,
    })
}

/// Verifies an HDR RGB/RGBA float buffer contains zero NaN or Infinite values (§13).
pub fn verify_hdr_buffer_finite(hdr_floats: &[f32]) -> Result<usize> {
    let mut bad = 0usize;
    for &v in hdr_floats {
        if !v.is_finite() {
            bad += 1;
        }
    }
    if bad > 0 {
        bail!("HDR buffer contains {bad} non-finite (NaN/Inf) values");
    }
    Ok(hdr_floats.len())
}

// ============================================================================
// MANDATO 31 WS28 — TEMPORAL MOTION FLICKER / SHIMMER / SSIM SEQUENCE ANALYZER
// & DARK-INTERIOR LIGHT-LEAKING AUDIT
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemporalMotionQualityReport {
    pub frame_count: usize,
    pub width: u32,
    pub height: u32,
    pub avg_interframe_ssim: f64,
    pub min_interframe_ssim: f64,
    pub avg_interframe_mae_0_255: f64,
    /// Fraction of pixels exhibiting `A -> B -> A` high-frequency alternating sign reversal > 18/255.
    pub alternating_flicker_fraction: f64,
    pub corrupted_or_blank_frames: usize,
    pub passed: bool,
}

/// Evaluates temporal stability, inter-frame SSIM, and high-frequency alternating shimmering/flicker
/// across an ordered sequence of `RGBA8` frames rendered along a smooth camera motion trajectory (`WS28`).
pub fn analyze_temporal_motion_sequence(
    frames_rgba: &[Vec<u8>],
    width: u32,
    height: u32,
) -> Result<TemporalMotionQualityReport> {
    let expected = (width as usize) * (height as usize) * 4;
    if frames_rgba.len() < 3 {
        bail!("Temporal motion analysis requires at least 3 frames");
    }
    for (idx, f) in frames_rgba.iter().enumerate() {
        if f.len() != expected {
            bail!(
                "Frame {idx} size mismatch: got {}, expected {expected}",
                f.len()
            );
        }
    }

    let mut blank_frames = 0usize;
    for f in frames_rgba {
        let non_black = f
            .chunks_exact(4)
            .filter(|p| p[0] > 4 || p[1] > 4 || p[2] > 4)
            .count();
        if non_black * 20 < (width as usize * height as usize) {
            blank_frames += 1;
        }
    }

    let mut ssim_sum = 0.0f64;
    let mut min_ssim = 1.0f64;
    let mut mae_sum = 0.0f64;
    let pairs = frames_rgba.len() - 1;
    for win in frames_rgba.windows(2) {
        let ssim = crate::image_metrics::compute_ssim_rgba8(&win[0], &win[1]) as f64;
        let rep = compare_rgba8_images(
            &win[0],
            &win[1],
            width,
            height,
            VisualRegressionTolerance::default(),
            None,
        )?;
        ssim_sum += ssim;
        min_ssim = min_ssim.min(ssim);
        mae_sum += rep.mae;
    }

    let px_count = (width as usize) * (height as usize);
    let mut flicker_events = 0usize;
    let triplets = frames_rgba.len() - 2;
    for tri in frames_rgba.windows(3) {
        for p in 0..px_count {
            let b = p * 4;
            let l0 = 0.2126 * tri[0][b] as f32
                + 0.7152 * tri[0][b + 1] as f32
                + 0.0722 * tri[0][b + 2] as f32;
            let l1 = 0.2126 * tri[1][b] as f32
                + 0.7152 * tri[1][b + 1] as f32
                + 0.0722 * tri[1][b + 2] as f32;
            let l2 = 0.2126 * tri[2][b] as f32
                + 0.7152 * tri[2][b + 1] as f32
                + 0.0722 * tri[2][b + 2] as f32;
            let d01 = l1 - l0;
            let d12 = l2 - l1;
            // High-frequency oscillation reversal > 18 luma units on consecutive steps
            if d01.abs() > 18.0 && d12.abs() > 18.0 && d01 * d12 < 0.0 {
                flicker_events += 1;
            }
        }
    }
    let flicker_frac = flicker_events as f64 / (px_count * triplets).max(1) as f64;
    let avg_ssim = ssim_sum / pairs as f64;

    Ok(TemporalMotionQualityReport {
        frame_count: frames_rgba.len(),
        width,
        height,
        avg_interframe_ssim: avg_ssim,
        min_interframe_ssim: min_ssim,
        avg_interframe_mae_0_255: mae_sum / pairs as f64,
        alternating_flicker_fraction: flicker_frac,
        corrupted_or_blank_frames: blank_frames,
        passed: blank_frames == 0 && avg_ssim >= 0.75 && flicker_frac < 0.03,
    })
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct LightLeakingAudit {
    pub roi_mean_luma_0_255: f64,
    pub max_allowed_luma_0_255: f64,
    pub passed: bool,
}

/// Checks an occluded shadow/wall interior ROI `[x, y, w, h]` to ensure GI/shadow light leaking stays bounded (`WS28`).
pub fn audit_dark_roi_light_leaking(
    rgba: &[u8],
    img_w: u32,
    img_h: u32,
    roi_xywh: [u32; 4],
    max_allowed_luma: f64,
) -> LightLeakingAudit {
    let mut sum = 0.0f64;
    let mut cnt = 0usize;
    let x_end = (roi_xywh[0] + roi_xywh[2]).min(img_w);
    let y_end = (roi_xywh[1] + roi_xywh[3]).min(img_h);
    for y in roi_xywh[1].min(img_h)..y_end {
        for x in roi_xywh[0].min(img_w)..x_end {
            let idx = ((y * img_w + x) * 4) as usize;
            if idx + 3 < rgba.len() {
                sum += 0.2126 * rgba[idx] as f64
                    + 0.7152 * rgba[idx + 1] as f64
                    + 0.0722 * rgba[idx + 2] as f64;
                cnt += 1;
            }
        }
    }
    let mean = if cnt > 0 { sum / cnt as f64 } else { 0.0 };
    LightLeakingAudit {
        roi_mean_luma_0_255: mean,
        max_allowed_luma_0_255: max_allowed_luma,
        passed: mean <= max_allowed_luma,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visual_regression_detects_identical_and_divergent_images_with_heatmap() {
        let golden = vec![128u8; 16 * 16 * 4];
        let rep_same = compare_rgba8_images(
            &golden,
            &golden,
            16,
            16,
            VisualRegressionTolerance::default(),
            None,
        )
        .unwrap();
        assert!(rep_same.passed && rep_same.psnr_db >= 99.0 && rep_same.mae == 0.0);

        let mut broken = golden.clone();
        for p in broken.chunks_exact_mut(4).take(64) {
            p[0] = 255;
            p[1] = 0;
        }
        let tmp = std::env::temp_dir().join("rde_mandato28_diff_heatmap.png");
        let rep_diff = compare_rgba8_images(
            &golden,
            &broken,
            16,
            16,
            VisualRegressionTolerance::default(),
            Some(&tmp),
        )
        .unwrap();
        assert!(!rep_diff.passed);
        assert!(tmp.is_file());
        let _ = std::fs::remove_file(&tmp);

        assert!(verify_hdr_buffer_finite(&[0.0, 1.5, 12.0]).is_ok());
        assert!(verify_hdr_buffer_finite(&[0.0, f32::NAN, 1.0]).is_err());
    }
}
