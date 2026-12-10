# MANDATO 33 — Lighting, Native `.hdr` IBL & GI Report (`WS09`, `WS11`, `WS12`)

**Implementation**: [rtx_production.rs](file:///d:/Storage/Project/Engine/crates/engine_render/src/vulkan/rtx_production.rs), [vulkan_renderer.rs](file:///d:/Storage/Project/Engine/crates/engine_render/src/vulkan_renderer.rs), [path_tracer.rs](file:///d:/Storage/Project/Engine/crates/engine_render/src/path_tracer.rs)  
**Machine-Readable Telemetry**: [mandato33_full_suite_report.json](file:///d:/Storage/Project/Engine/docs/benchmarks/mandato33/mandato33_full_suite_report.json)

## 1. Native `.hdr` Equirectangular IBL Pipeline (`WS09`)

- Upgraded `PersistentRtxEngine` to reserve descriptor slot `RT_HDRI_TEXTURE_SLOT = 127` in `pbr_textures` for a genuine **`1024×512` `vk::Format::R16G16B16A16_SFLOAT`** equirectangular HDRI texture decoded directly from Poly Haven `.hdr` files via `image::open(path)?.into_rgb32f()` with full hardware mipmaps.
- Added `ProdParamsGpu::hdri_cfg` (`[enabled, rotation_rad, intensity, checkerboard_gi]`) and `VulkanRenderer::load_rtx_hdri_environment` / `clear_rtx_hdri_environment`.
- `eval_physical_sky(dir)` samples the real GPU HDRI texture for sky miss rays, 1-bounce diffuse GI sky rays, and specular reflection rays (visible directly on the Chrome sphere, `sci_fi_turret` glass dome, `ToyCar` clearcoat, and forest stream water).

## 2. Five-Environment Calibration & Rotation Proof (`1920×1080` Hardware RTX)

| Tag | Source `.hdr` File (Poly Haven CC0) | GPU Format & Extent | Rotation | Intensity | 1080p RTX GPU Time | Output PNG |
| :--- | :--- | :--- | ---: | ---: | ---: | :--- |
| `01_studio_rot0` | `studio_small_09_2k.hdr` | `RGBA16F` `1024×512` | `0°` | `1.00` | `22.12 ms` | `hdri_01_studio_rot0_1080p.png` |
| `02_studio_rot120` | `studio_small_09_2k.hdr` | `RGBA16F` `1024×512` | `120°` | `1.00` | `21.99 ms` | `hdri_02_studio_rot120_1080p.png` |
| `03_daylight` | `kloofendal_48d_partly_cloudy_puresky_2k.hdr` | `RGBA16F` `1024×512` | `0°` | `1.00` | `20.67 ms` | `hdri_03_daylight_1080p.png` |
| `04_sunset` | `venice_sunset_2k.hdr` | `RGBA16F` `1024×512` | `30°` | `1.15` | `23.71 ms` | `hdri_04_sunset_1080p.png` |
| `05_night` | `rogland_clear_night_2k.hdr` | `RGBA16F` `1024×512` | `0°` | `1.35` | `18.04 ms` | `hdri_05_night_1080p.png` |

- **Mathematical Rotation Proof**: `PSNR(studio_rot0 vs studio_rot120) = 11.69 dB` (`hdri_rotation_proven_effective: true`).
- **Environment Lighting Delta**: `PSNR(studio_rot0 vs night) = 17.06 dB`.

## 3. Honest GI / DDGI / ReSTIR Status (`WS11`, `WS12`)

- **Hardware RTX 1-Bounce Diffuse GI + Native `.hdr` IBL**: **`VISUALLY VERIFIED`** across all 5 curated slices and HDRI calibration scenes.
- **Cascaded DDGI Probe Volumes & ReSTIR DI/GI**: Core mathematical/compute implementations exist (`ddgi.rs`, `clustered_lighting.rs`), but dynamic probe relocation and temporal reservoir reuse in the primary Raster forward pass remain **`PARTIAL`**.
