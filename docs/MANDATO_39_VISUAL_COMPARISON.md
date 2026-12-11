# MANDATO 39 — Visual Comparison & 10-Slice Showcase Evidence (WS14–WS15)

Renderer: `engine_render::path_tracer::PtScene` (BVH multi-bounce Monte Carlo reference) + live WGSL kernels verified on **NVIDIA GeForce RTX 3060 (12 GB)**
Resolution: `320×180` @ `24 SPP`, `4 bounces`, deterministic `seed = 42`, firefly clamp `16.0`
Screenshot Directory: `D:\rde-m39-evidence\screenshots\`

## 10 Vertical Slices Rendered Live

| # | Slice ID | Scene | Render Time (ms) | NaN/Inf Pixels | Screenshot |
|---:|---|---|---:|---:|---|
| 1 | `01_photorealistic_apartment` | Furnished Apartment (Wood, Plaster, Marble, Ceramic, Glass) | 139.43 | 0 | `01_photorealistic_apartment_agx.png` |
| 2 | `02_urban_daylight` | Urban Daylight Street (Concrete, Brick, Asphalt, Glass) | 96.56 | 0 | `02_urban_daylight_agx.png` |
| 3 | `03_urban_night_wet` | Urban Night with Wet Asphalt & Neon Reflections | 73.36 | 0 | `03_urban_night_wet_agx.png` |
| 4 | `04_automotive_showroom` | Automotive Metallic Clear-Coat Showroom | 90.94 | 0 | `04_automotive_showroom_agx.png` |
| 5 | `05_character_photo_studio` | Character LookDev 3-Point Photo Studio | 69.50 | 0 | `05_character_photo_studio_agx.png` |
| 6 | `06_dense_forest` | Dense Forest & Foliage Canopy | 146.92 | 0 | `06_dense_forest_agx.png` |
| 7 | `07_natural_water` | Natural Lake & Beer-Lambert Water (`IOR 1.333`) | 60.34 | 0 | `07_natural_water_agx.png` |
| 8 | `08_fantasy_sanctuary` | Fantasy Arcane Sanctuary | 69.78 | 0 | `08_fantasy_sanctuary_agx.png` |
| 9 | `09_horror_corridor` | Controlled Low-Key Horror Corridor | 247.93 | 0 | `09_horror_corridor_agx.png` |
| 10 | `10_anime_cinematic` | Anime Cinematic Urban Sunset | 82.64 | 0 | `10_anime_cinematic_agx.png` |

## Before / After Comparisons (Slice 01)
- **ACES Filmic vs AgX Display Transform**: `01_photorealistic_apartment_aces.png` vs `01_photorealistic_apartment_agx.png` (difference heatmap: `01_tonemap_aces_vs_agx_heatmap.png`). AgX preserves highlight chromaticity without midtone washout (`SSIM = 0.9508`, intentional filmic improvement).
- **4 SPP vs 24 SPP Multi-Bounce Convergence**: `01_photorealistic_apartment_4spp.png` vs `01_photorealistic_apartment_agx.png` (difference heatmap: `01_convergence_4spp_vs_24spp_heatmap.png`, `PSNR = 25.06 dB`, `SSIM = 0.9069`).

## Reproducible Command
```powershell
$env:CARGO_TARGET_DIR = "D:\rde-p01-target"
cargo run --release -p engine_render --example dragon_visual_fidelity_showcase
```
