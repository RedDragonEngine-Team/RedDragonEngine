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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visual_regression_detects_identical_and_divergent_images_with_heatmap() {
        let golden = vec![128u8; 16 * 16 * 4];
        let rep_same = compare_rgba8_images(&golden, &golden, 16, 16, VisualRegressionTolerance::default(), None).unwrap();
        assert!(rep_same.passed && rep_same.psnr_db >= 99.0 && rep_same.mae == 0.0);

        let mut broken = golden.clone();
        for p in broken.chunks_exact_mut(4).take(64) {
            p[0] = 255;
            p[1] = 0;
        }
        let tmp = std::env::temp_dir().join("rde_mandato28_diff_heatmap.png");
        let rep_diff = compare_rgba8_images(&golden, &broken, 16, 16, VisualRegressionTolerance::default(), Some(&tmp)).unwrap();
        assert!(!rep_diff.passed);
        assert!(tmp.is_file());
        let _ = std::fs::remove_file(&tmp);

        assert!(verify_hdr_buffer_finite(&[0.0, 1.5, 12.0]).is_ok());
        assert!(verify_hdr_buffer_finite(&[0.0, f32::NAN, 1.0]).is_err());
    }
}
