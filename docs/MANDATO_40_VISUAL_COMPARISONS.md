# MANDATO 40 — Visual Comparisons & 23-Scene Laboratory Evidence (WS21 & WS23)

Screenshot Directory: `D:\rde-m40-evidence\screenshots\` (23 scene PNGs + `01_cornell_neutral.png` + `01_cornell_agx_vs_neutral_heatmap.png`)
Renderer: Real `engine_render::path_tracer::PtScene` (BVH multi-bounce Monte Carlo) + live WGSL kernels verified on **NVIDIA GeForce RTX 3060 12 GB**.

## Key Visual Comparisons
1. **Cornell Box Multi-Bounce Color Bleeding (`01_cornell_color_bleed.png` vs `01_cornell_neutral.png`)**:
   - AgX vs Khronos PBR Neutral display transform (`PSNR = 19.67 dB`, `SSIM = 0.9523`, `MAE = 23.06`, heatmap: `01_cornell_agx_vs_neutral_heatmap.png`).
   - AgX preserves saturated red/green indirect bounce and bright highlight roll-off without midtone washout; PBR Neutral preserves exact product albedo hue.
2. **All 23 WS21 Laboratory Scenes**:
   - Every single scene rendered with `0 NaN/Inf` pixels, deterministic seed `40`, covering: Cornell Box, Material Sphere Grid, Area Soft Shadows, Contact Shadows, Furnished Apartment, Window-Only Interior, Emissive Room, Mirror Room, Layered Glass, Overlapping Transparencies, Water/Caustics, Wet Floor, POM/Microgeometry, Automotive Clear-Coat, Character Close-Up, Foliage Canopy, Night Neon, Volumetric Shafts, High-Contrast HDR, Anime Cinematic, 12-Light Dynamic Stress, Thin-Geometry Temporal Stress, and Animated+Transparent Stress.

## Reproducible Command
```powershell
$env:CARGO_TARGET_DIR = "D:\rde-p01-target"
cargo run --release -p engine_render --example dragon_graphics_ultimate_lab
```
