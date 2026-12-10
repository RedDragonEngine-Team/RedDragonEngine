# MANDATO 34 — Vegetation, Atmosphere & Volumetrics Report (WS18 / WS20)

**Status**: Two-Sided Foliage Backlit Subsurface Transmission (M34), Alpha-Coverage Mipmaps, GPU-Driven Instancing/Culling, Analytic Height Fog (Beer-Lambert + Dual-Lobe Henyey-Greenstein) & Procedural Sky: **`VISUALLY_VERIFIED`** · GPU Wind Vertex Animation, Impostors, Froxel Volumetric Fog & Volumetric Cloud Raymarching: **`SCAFFOLD_ONLY` / `PARTIAL`**.

## 1. Real assets & live improvements

- `D:\materiale-per-engine` contains no vegetation/tree models; per mandate rules, licence-verified CC0 Poly Haven botanical models (`anthurium_botany_01`, `calathea_orbifolia_01`, `celandine_01`, `dead_quiver_trunk`, `dead_tree_trunk`) + boulders/rocks were combined with `Cozy Stone Village House.glb` and `valley_of_desolation_4k.exr` in **`04_forest_and_nature`**.
- **Mandato 34 live shader upgrade (`WS18`)**: separated `MaterialShadingModel::TwoSidedFoliage` into its own live Raster shading path (`shading_model == 11` in `shaders.rs`) with leaf-tinted backlit subsurface transmission and shadow casting, instead of aliasing it to human skin shading (`shading_model == 3`).
- **Atmosphere & HDRI compatibility (`WS20`/`WS21`)**: `SKY_WGSL` seamlessly switches between the procedural Rayleigh/Mie sky + starfield/moon and the bound `.exr`/`.hdr` equirectangular backdrop (with extracted solar disc) using the exact same exposure and tonemapper (`tonemap.wgsl`) as the scene pass.

## 2. Known limits

- `crates/engine_render/src/volumetric.rs` (3D froxel fog, volumetric clouds, sky-view LUT) is CPU-only / isolated `#[ignore]` GPU test (`shader_vulkan_tests.rs:923`), not wired into `render_frame.rs`.
- GPU vertex wind sway / branch bending and foliage impostor billboards remain **`NOT_IMPLEMENTED`** in `SCENE_WGSL`.
