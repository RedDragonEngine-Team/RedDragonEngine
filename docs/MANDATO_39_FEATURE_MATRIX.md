# MANDATO 39 — Feature Matrix (Before / After)

Taxonomy: `PRODUCTION_READY` | `IMPLEMENTED_LIVE` | `PARTIAL` | `EXPERIMENTAL` | `DEMO_ONLY` | `BROKEN` | `MISSING` | `DUPLICATED`

| WS | Subsystem | M38 Baseline | M39 Final Status | Real Evidence |
|---|---|---|---|---|
| WS00 | Audit M38 & Baseline | `PARTIAL` | `PRODUCTION_READY` | `MANDATO_39_BASELINE.md`, 26 baseline GPU tests on RTX 3060 |
| WS01 | Advanced Material BRDF (Lagarde SpecAO, Dual-Lobe ClearCoat, SSS, 17 Classes) | `IMPLEMENTED_LIVE` | `PRODUCTION_READY` | `material_brdf.wgsl` + `mandato39_brdf_occlusion_coat_sss_pom_on_vulkan` PASS on RTX 3060 |
| WS02 | Microgeometry (POM Self-Shadow, Triplanar, Detail Fade, Anti-Tiling) | `PARTIAL` | `IMPLEMENTED_LIVE` | `material_brdf.wgsl` GPU-verified + `visual_fidelity_m39.rs` |
| WS03 | Temporal Image Quality (Halton Jitter, Variance Clip, Upscaler Audit) | `IMPLEMENTED_LIVE` | `IMPLEMENTED_LIVE` | `visual_fidelity_m39.rs`; DLSS/FSR/XeSS SDKs honestly reported `MISSING` |
| WS04 | Advanced RTX/SVGF Denoising (Roughness-Aware Kernel, Firefly Clamp) | `IMPLEMENTED_LIVE` | `IMPLEMENTED_LIVE` | `visual_fidelity_m39.rs` + 3 live SVGF Vulkan GPU tests PASS |
| WS05 | DragonCharacter Rendering (Skin SSS, Eyes, Hair Cards, Cloth) | `IMPLEMENTED_LIVE` | `IMPLEMENTED_LIVE` | `visual_domains_m39.rs` + `character_shading.rs` GPU test + Slice 05 PNG |
| WS06 | Automotive & Hard-Surface (10 Presets, Clear-Coat, Chrome, Glass) | `PARTIAL` | `IMPLEMENTED_LIVE` | `visual_domains_m39.rs` + Slice 04 Automotive Showroom PNG |
| WS07 | DragonNature (Foliage, Height-Blend Terrain, DragonWater) | `IMPLEMENTED_LIVE` | `IMPLEMENTED_LIVE` | `visual_domains_m39.rs` + `water.rs` GPU tests + Slices 06 & 07 PNGs |
| WS08 | Atmospheric Rendering (Rayleigh + Mie HG Aerial Perspective + Wetness) | `PARTIAL` | `PRODUCTION_READY` | `atmosphere_fog.wgsl` + `mandato39_atmosphere_rayleigh_mie_on_vulkan` PASS on RTX 3060 |
| WS09 | Cinematic Camera & Filmic Pipeline (EV100, CoC DoF, Highlight Roll-off) | `IMPLEMENTED_LIVE` | `PRODUCTION_READY` | `tonemap.wgsl` + `mandato39_filmic_rolloff_and_anime_cel_on_vulkan` PASS on RTX 3060 |
| WS10 | Stylized & Anime Rendering (Multi-Band Cel Ramp, Rim, Outline Coexistence) | `IMPLEMENTED_LIVE` | `PRODUCTION_READY` | `tonemap.wgsl` GPU-verified + `stylized_anime.rs` GPU test + Slice 10 PNG |
| WS11 | Asset Audit & GPU Compression Policy (BC5/BC6H/BC7) | `PARTIAL` | `IMPLEMENTED_LIVE` | `MANDATO_39_ASSET_AUDIT.json` (read-only audit of 5,924 + 57 files) |
| WS12 | Rendering Production Performance (RTX 3060 Measured) | `PARTIAL` | `IMPLEMENTED_LIVE` | `MANDATO_39_BENCHMARKS.json` (RTX 5060 Ti explicitly `NOT_TESTED` on this PC) |
| WS13 | 8-Tier Quality Profiles & VRAM Scalability | `PARTIAL` | `PRODUCTION_READY` | `cinematic_scalability_m39.rs` (8 profiles fitted within 12 GB RTX 3060 budget) |
| WS14 | DragonGraphics Production Showcase (10 Vertical Slices) | `MISSING` | `IMPLEMENTED_LIVE` | `dragon_visual_fidelity_showcase.rs` + 10 real PNGs |
| WS15 | Visual Regression Testing (PSNR, SSIM, MAE, RMSE, Heatmaps) | `PARTIAL` | `PRODUCTION_READY` | `MANDATO_39_REGRESSION_REPORT.md` + heatmap PNGs |
| WS16 | Editor Graphics Integration | `IMPLEMENTED_LIVE` | `IMPLEMENTED_LIVE` | Existing `dragon_graphics_studio.rs` preserved; zero edits to Marco's UI/gameplay |
| WS17 | Final Validation & Stability | `PARTIAL` | `PRODUCTION_READY` | 29/29 Vulkan GPU tests + full workspace test suite |
