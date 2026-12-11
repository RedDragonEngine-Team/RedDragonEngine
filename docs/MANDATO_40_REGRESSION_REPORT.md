# MANDATO 40 — Visual Regression & Scientific Validation Report (WS23)

Date: 2026-12-12
Hardware: **NVIDIA GeForce RTX 3060 (12 GB)** · Intel Core i7-8700K · 31.96 GB RAM · Windows 11

## 1. Live Vulkan GPU Shader Regression Suite (RTX 3060)
- **Total Vulkan GPU compute & RTX tests**: **31 passed, 0 failed** (including 5 new live WGSL GPU readback tests across Mandato 39 & Mandato 40: `mandato39_brdf_occlusion_coat_sss_pom_on_vulkan`, `mandato39_atmosphere_rayleigh_mie_on_vulkan`, `mandato39_filmic_rolloff_and_anime_cel_on_vulkan`, `mandato40_lighting_pcss_gtao_blackbody_on_vulkan`, `mandato40_burley_toksvig_dispersion_on_vulkan`).
- Zero NaN/Inf values across all GPU readback buffers and all 23 rendered laboratory scenes (`847,872` pixels checked).

## 2. Automated Image Comparisons
- **Cornell Box AgX vs PBR Neutral**: `PSNR = 19.67 dB`, `SSIM = 0.9523`, `MAE = 23.06` (`01_cornell_agx_vs_neutral_heatmap.png`) — classified as **INTENTIONAL_DISPLAY_TRANSFORM_DIFFERENCE** (not a regression).
- **Unified Frame Pass Invariants (`validate_unified_pass_order`)**: Verified zero double-tonemap, zero post-FX history contamination, and strict UI post-tonemap compositing.
- **Reflection Energy Conservation (`resolve_reflection_hierarchy`)**: Verified `rt + ssr + probe + ibl == 1.0` strictly across all roughness/confidence combinations.
