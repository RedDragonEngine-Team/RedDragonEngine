# MANDATO 34 — Dynamic Global Illumination Report (WS09)

**Status**: Live Raster 6-Axis Ambient Cube GI + Live Raster SH9 HDRI Irradiance + Live Hardware RTX 1-Bounce GI: **`VISUALLY_VERIFIED`** · GPU DDGI Probe Volumes / Relocation / Scrolling: **`SCAFFOLD_ONLY`**.

## 1. Verified architecture

| Technique | Classification | Code evidence |
| :--- | :--- | :--- |
| CPU 6-Axis Ambient Cube GI (`DynamicGiSystem`) | **`LIVE_INTEGRATED`** | `crates/engine_render/src/gi.rs`, `render_frame.rs:527`, `shaders.rs:sample_ambient_cube` |
| Live Raster L2 SH9 HDRI Irradiance + GGX Specular IBL (M34) | **`VISUALLY_VERIFIED`** | `hdri_studio.rs`, `env_ibl.rs`, `hdri_env.wgsl`, `shaders.rs` — real cosine-convolved diffuse GI from `.exr`/`.hdr` environments |
| Hardware RTX 1-Bounce Diffuse GI (`VK_KHR_ray_query`) + Checkerboard Half-Res | **`VISUALLY_VERIFIED`** | `rtx_production.rs:936–952` |
| Cascaded DDGI Probe Hierarchy (`ddgi.rs`) | **`SCAFFOLD_ONLY`** | CPU math & Editor Studio preview only; not bound to `SCENE_WGSL` or updated via GPU ray queries |

## 2. Gaps vs UE5 Lumen / GPU DDGI

True GPU-updated DDGI probe volumes (octahedral irradiance + Chebyshev depth/visibility atlases, probe relocation, classification, and scrolling sampled directly in `SCENE_WGSL`) remain **`SCAFFOLD_ONLY`**. In Raster mode, interior indirect bounce still relies on the 6-axis ambient cube (or bound HDRI SH9), whereas Hardware RTX traces genuine 1-bounce ray-queried GI with color bleeding.
