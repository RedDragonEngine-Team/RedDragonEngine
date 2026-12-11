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

#[cfg(test)]
mod tests {
    use super::*;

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
