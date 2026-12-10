# MANDATO 34 — HDRI Studio Report (WS21)

**Status**: **`VISUALLY_VERIFIED`** (live in both Raster and Hardware RTX, plus Editor Studio controls & DDC).

## 1. What was built

- **OpenEXR + Radiance `.hdr` decoding** (`image` `exr` feature via pure-Rust `exr 1.74.3`, PIZ/ZIP/RLE): previously `.exr` could not be loaded at all; all 6 user 4K `.exr` files in `D:\materiale-per-engine\HDRIs\` now decode natively.
- **Core module** [`crates/engine_render/src/hdri_studio.rs`](../crates/engine_render/src/hdri_studio.rs):
  - Energy-preserving solid-angle-weighted (`sin θ`) equirectangular downsampling (`downsample_equirect`) — relative energy error `< 1e-5` even with a 1-pixel 160K-nit sun.
  - Luminance statistics & dynamic-range measurement (`compute_stats`).
  - **Solar disc extraction** (`extract_sun`, 3° cone): separates compact suns (>50× surrounding sky ring) into an analytic directional light (`sun_to_directional_light`) so the sun is shadowed in Raster/RTX without double-counting.
  - **GGX-prefiltered specular pyramid** (`prefilter_ggx_pyramid`, 6 mips, Karis 2013 split-sum with filtered importance sampling on Rayon).
  - **L2 SH9 diffuse irradiance** (`Sh9Irradiance::from_hdri`) + **2D PBRT-style importance sampler** (`EnvImportanceSampler`, verified `∫ pdf dω = 1.0`).
  - **Persistent DDC** (`Saved/DDC/hdri/*.rdehdri`, versioned + corrupt-file recovery) + ACES-tonemapped sRGB thumbnails (`Saved/DDC/thumbnails/hdri_*.png`).
- **Live Raster + RTX GPU integration** ([`crates/engine_render/src/vulkan/env_ibl.rs`](../crates/engine_render/src/vulkan/env_ibl.rs), [`crates/engine_render/src/hdri_env.wgsl`](../crates/engine_render/src/hdri_env.wgsl), `VulkanRenderer::load_hdri_environment`):
  - Persistent `1024×512` `R16G16B16A16_SFLOAT` 6-mip image bound once at descriptor bindings 12/13 (zero descriptor rewrites on HDRI swap).
  - Independent controls wired live into `RenderSettings` and the Editor Studio (`WS30`): `raster_hdri_enabled`, `hdri_rotation_deg`, `hdri_intensity`, `hdri_background_intensity`, `hdri_specular_intensity`, `hdri_diffuse_intensity`, plus live `.exr`/`.hdr` path load/clear.

## 2. All 6 real 4K OpenEXR assets (`D:\materiale-per-engine`, read-only)

Raw data: [`benchmarks/mandato34/hdri_studio/hdri_studio.json`](benchmarks/mandato34/hdri_studio/hdri_studio.json).

| Asset | Size | Full 4K decode | Cold load (1024²) | Warm DDC | DR (stops) | Peak lum | Energy err | Sun extracted |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | :--- |
| `bellapais_abbey_cloister_4k.exr` | 77.5 MB | 1978 ms | 2105 ms | 2.9 ms | 9.7 | 62.0 | `0.00000` | None (interior/shaded) |
| `bellapais_abbey_ruins_4k.exr` | 81.5 MB | 2141 ms | 2327 ms | 7.3 ms | 7.6 | 6.5 | `0.00000` | None (overcast) |
| `docklands_02_4k.exr` | 79.8 MB | 2304 ms | 2862 ms | 5.0 ms | 23.3 | 161,924.1 | `0.00000` | 79.6% energy |
| `sundowner_overlook_4k.exr` | 83.1 MB | 2566 ms | 3539 ms | 34.6 ms | 24.2 | 148,379.3 | `0.00000` | 74.2% energy |
| `aarfontein_dawn_4k.exr` | 92.1 MB | 1443 ms | 970 ms | 5.9 ms | 20.8 | 27,717.4 | `0.00000` | 11.9% energy |
| `valley_of_desolation_4k.exr` | 78.8 MB | 4420 ms | 3892 ms | 37.6 ms | 24.3 | 151,363.9 | `0.00000` | 71.2% energy |

- **GPU bake + upload** (warm DDC, 96-sample 6-mip GGX prefilter on i7-8700K): ~986–1128 ms total (~903–1016 ms CPU Rayon prefilter, 9.5–34.6 ms GPU upload).
- **Rotation verification (Raster)**: `0°` vs `120°` PSNR = **`15.62 dB`** (proves live equirectangular + SH9 rotation affects both sky backdrop and PBR reflections/irradiance).
- **Unit tests**: 6/6 PASS (`hdri_studio::tests::*`).

## 3. Known limits

- Equirectangular storage is used directly (no cubemap conversion pass); poles can show minor filtering anisotropy.
- `load_hdri_environment` prefilters synchronously on Rayon (~1 s) before upload; background async streaming of the prefilter task and real-time blending between two HDRIs remain future work.
