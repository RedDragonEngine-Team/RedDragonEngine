# MANDATO 30 — Visual Quality, Regression Heatmaps & DragonVault Audit Report (§19, §22, §25)

All images referenced below were **rendered directly on the NVIDIA GeForce RTX 5060 Ti** via native `DEVICE_LOCAL` offscreen Vulkan render targets (`swapchain_clamped: false`) and visually inspected to detect and eliminate geometric, normal, wave-scaling, and transparency defects.

---

## 1. Rendered Showcase Captures (`docs/benchmarks/mandato30/screenshots/`)

| Capture File | Resolution | Showcase Environment & Verified Visual Features |
|---|---|---|
| [`01_mediterranean_street_1080p.png`](../docs/benchmarks/mandato30/screenshots/01_mediterranean_street_1080p.png) | `1920×1080` | **Env 4 — Mediterranean Urban Street**: Warm afternoon streetlights casting golden point-light pools on cobblestone, 3D balconies, recessed shutters, and Sicilian palms under atmospheric sky gradient. |
| [`02_mediterranean_street_4k_native.png`](../docs/benchmarks/mandato30/screenshots/02_mediterranean_street_4k_native.png) | `3840×2160` | **Env 4 — Native 4K UHD Reference (`8,294,400` px)**: Razor-sharp wrought-iron balcony railings and distant facade edges without swapchain upscaling blur. |
| [`03_automotive_clearcoat_1080p.png`](../docs/benchmarks/mandato30/screenshots/03_automotive_clearcoat_1080p.png) | `1920×1080` | **Env 6 — Automotive Showroom**: ClearCoat car chassis, angled windshield glass, alloy rims, rubber tires resting at `y = 0`, emissive LED headlights, and overhead softbox area light + cast shadow. |
| [`04_mediterranean_ocean_gerstner_1080p.png`](../docs/benchmarks/mandato30/screenshots/04_mediterranean_ocean_gerstner_1080p.png) | `1920×1080` | **Env 10 — Calm Mediterranean Sea (Gerstner)**: Smooth multi-wave Gerstner swells, grazing Fresnel sky reflection, turquoise shallow-water scattering, and emergent coastal boulders. |
| [`05_stormy_ocean_phillips_fft_1080p.png`](../docs/benchmarks/mandato30/screenshots/05_stormy_ocean_phillips_fft_1080p.png) | `1920×1080` | **Env 15 — Stormy Phillips-FFT Ocean & Reef**: Normalized `1/N` 2D inverse-DFT Phillips wave spectrum combined with stormy swells, crest foam modulation, reef rocks, and glowing lighthouse beacon. |
| [`06_snowy_alpine_clipmap_1080p.png`](../docs/benchmarks/mandato30/screenshots/06_snowy_alpine_clipmap_1080p.png) | `1920×1080` | **Env 18 — Snowy Alpine Clipmap Mountain**: Concentric `L0/L1/L2` Geometry Clipmap terrain rings with central-difference analytical normals and 4-layer elevation/slope splatting (snow crest → rocky ridge → alpine grass). |
| [`07_cornell_raster_1080p.png`](../docs/benchmarks/mandato30/screenshots/07_cornell_raster_1080p.png) | `1920×1080` | **Env 14 — Cornell Box (Direct/SH Raster Baseline)**: Ceiling rect light, red/green walls, rotated tall box, gold & chrome spheres. |
| [`08_cornell_hardware_rtx_1080p.png`](../docs/benchmarks/mandato30/screenshots/08_cornell_hardware_rtx_1080p.png) | `1920×1080` | **Env 14 — Cornell Box (16-Frame Temporal SVGF Hardware `VK_KHR_ray_query` RTX)**: True mirror reflections of red/green walls & ceiling area light in the chrome and gold spheres, soft area-light penumbrae, and multi-bounce red/green color bleeding! |
| [`09_decal_oit_glass_lab_1080p.png`](../docs/benchmarks/mandato30/screenshots/09_decal_oit_glass_lab_1080p.png) | `1920×1080` | **Env 19 — Decal & OIT Translucent Glass Lab**: Three overlapping tinted glass panes (cyan, amber, magenta) cleanly transmitting the golden sphere behind all three layers, plus wet puddle reflection patch on asphalt. |
| [`10_virtual_geometry_arena_1080p.png`](../docs/benchmarks/mandato30/screenshots/10_virtual_geometry_arena_1080p.png) | `1920×1080` | **Env 20 — 100M Virtual Geometry & VFX Ultra Arena**: Elevated framing over the 24-pillar marble colonnade, alternating gold/copper cluster statues, and central HDR cyan plasma singularity core. |

---

## 2. Defects Caught & Fixed via Mandatory Visual Inspection (§19, §25)

1. **Phillips FFT Wave Spike Normalization (`water.rs`)**:
   - *Initial capture defect:* Summing `16 × 16 = 256` spatial Fourier modes without the `1/N` 2D DFT normalization factor and wrapping `vi % 256` across a `65`-vertex row stride produced jagged 6–8 meter triangular spikes.
   - *Fix verified visually:* Added `1.0 / (n as f32)` normalization in `evaluate_phillips_fft_tile` and proper 2D `(ix % 16, iz % 16)` tiling with crest-foam vertex shading, yielding natural rolling storm swells in `05_stormy_ocean_phillips_fft_1080p.png`.
2. **Alpine Geometry Clipmap Analytical Normals (`examples/dragon_graphics_ultimate/src/main.rs`)**:
   - *Initial capture defect:* Displacing `v.position[1]` on clipmap rings while leaving `v.normal = [0, 1, 0]` produced flat gray shading.
   - *Fix verified visually:* Computed central-difference surface gradients `(-dh/dx, 1, -dh/dz)` and applied `evaluate_terrain_splat_weights`, producing crisp 3D sunlit snow peaks and shadowed valleys in `06_snowy_alpine_clipmap_1080p.png`.
3. **Offscreen Two-Pass Opaque → Translucent Glass Ordering (`vulkan_renderer.rs`)**:
   - *Initial capture defect:* `benchmark_offscreen_raster_native` initially drew translucent glass panes with the opaque depth-writing pipeline, occluding the gold sphere behind the front pane.
   - *Fix verified visually:* Split offscreen draws into opaque (`pipeline_fill`) followed by translucent (`pipeline_vfx_alpha` depth-read-only blending) with cyan/amber/magenta glass materials, revealing the gold sphere cleanly through all 3 panes in `09_decal_oit_glass_lab_1080p.png`.
4. **Arena Camera Framing (`10_virtual_geometry_arena_1080p.png`)**:
   - *Initial capture defect:* Foreground pillar `ColonnadePillar_6` sat directly on `x = 0` in front of the central plasma core.
   - *Fix verified visually:* Raised and offset camera to `(2.2, 6.2, 14.5)`, providing an unobstructed hero view of the entire colonnade and plasma core.

---

## 3. Objective Visual Regression & Difference Heatmaps (`visual_regression.rs`)

| Comparison Pair | Resolution | MAE (`0..255`) | RMSE (`0..255`) | PSNR (`dB`) | Differing Pixels (`>4/255`) | Amplified Difference Heatmap PNG |
|---|---|---|---|---|---|---|
| **Calm Mediterranean Gerstner Ocean vs Stormy Phillips-FFT Ocean** | `1920×1080` | `15.03` | `22.56` | `21.06 dB` | `99.39%` | [`diff_heatmap_ocean_gerstner_vs_storm_fft.png`](../docs/benchmarks/mandato30/screenshots/diff_heatmap_ocean_gerstner_vs_storm_fft.png) |
| **Cornell Box Raster Baseline vs Hardware `VK_KHR_ray_query` RTX** | `1920×1080` | `67.13` | `82.69` | `9.78 dB` | `98.64%` | [`diff_heatmap_cornell_raster_vs_rtx.png`](../docs/benchmarks/mandato30/screenshots/diff_heatmap_cornell_raster_vs_rtx.png) |

In [`diff_heatmap_cornell_raster_vs_rtx.png`](../docs/benchmarks/mandato30/screenshots/diff_heatmap_cornell_raster_vs_rtx.png), the highest radiance delta concentrates on the mirror chrome/gold spheres (reflecting off-axis red/green walls and the ceiling area emitter), soft contact shadow penumbrae on the floor, and indirect color-bleeding bounce along the white back wall and tall box.

---

## 4. Expanded 838-Asset DragonVault Visual Contact Sheet Audit (`WS15`)

- **Contact Sheet PNG:** [`docs/benchmarks/mandato30/dragonvault_838_contact_sheet.png`](../docs/benchmarks/mandato30/dragonvault_838_contact_sheet.png) (`864 × 2256` px, `18` columns × `47` rows of `48 × 48` studio previews)
- **Total Indexed & Baked Assets:** **`838`** (`286` core official + `348` PBR material pack entries + `204` Mandato 30 procedural/CC0 presets across 8 next-gen families)
- **Non-Empty Verified Thumbnails:** **`838 / 838` (`100%`)**
- **Minimum Luma Standard Deviation:** **`29.48`** (zero blank, black, white, or flat-color placeholders)
- **Unique `blake3` Visual Pixel Signatures:** **`838 / 838` (`100.0%` unique!)** — every asset renders a distinct studio motif (PBR sphere with per-asset specular roughness power, cel-banded ink-outlined sphere for `anime_material_preset`, Fresnel wave horizon for `water_preset`, solar sky/cloud dome for `atmosphere_weather` & `post_process_profile`, and framed projection tile for `decal_preset` & `material_graph`).
