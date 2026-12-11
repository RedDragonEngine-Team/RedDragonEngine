# MANDATO 39 — Automated Visual Regression Report (WS15)

Date: 2026-12-12
Tooling: `engine_render::visual_regression::compare_rgba8_images` + `engine_render::image_metrics::{compute_psnr_rgba8, compute_ssim_rgba8}`
Evidence Dir: `D:\rde-m39-evidence\screenshots\`

## Measured Comparisons

| Comparison | PSNR (dB) | SSIM | MAE | RMSE | Diff Pixel Fraction | Heatmap | Classification |
|---|---:|---:|---:|---:|---:|---|---|
| `01_apartment_determinism_same_seed` | ∞ (`999.0`) | `1.0000` | `0.00` | `0.00` | `0.0000` | N/A | **PASS_BIT_EXACT** |
| `01_apartment_convergence_4spp_vs_24spp` | `25.06` | `0.9069` | `8.85` | `14.24` | `0.6566` | `01_convergence_4spp_vs_24spp_heatmap.png` | **MEASURED_NOISE_REDUCTION** |
| `01_apartment_tonemap_aces_vs_agx` | `20.33` | `0.9508` | `22.90` | `24.56` | `0.9993` | `01_tonemap_aces_vs_agx_heatmap.png` | **INTENTIONAL_FILMIC_IMPROVEMENT** |

## Non-Finite / NaN Audit Across All 10 Vertical Slices
- Total `NaN/Inf` pixels across all 10 rendered slices (`320×180 × 10 = 576,000` pixels): **`0`**.
- All 3 live Vulkan GPU shader regression tests added in Mandato 39 (`mandato39_brdf_occlusion_coat_sss_pom_on_vulkan`, `mandato39_atmosphere_rayleigh_mie_on_vulkan`, `mandato39_filmic_rolloff_and_anime_cel_on_vulkan`) passed on **NVIDIA GeForce RTX 3060 (DISCRETE_GPU)** with zero NaN/Inf outputs.
