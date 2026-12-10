# MANDATO 34 — Virtual Texturing & Texture Cooking Report (WS05 / WS06)

**Status**: Runtime BC1/BC5 + mipmapped RGBA PBR textures + DDC `.etex`: **`LIVE_INTEGRATED` / `GPU_VERIFIED`** · Sparse Virtual Texturing (`VK_SPARSE_RESIDENCY` / GPU page-table feedback): **`SCAFFOLD_ONLY`** · BC6H/BC7/KTX2/BasisU runtime decoding: **`NOT_IMPLEMENTED`**.

## 1. Verified code audit

| Capability | Classification | Code evidence |
| :--- | :--- | :--- |
| CPU-cooked BC1 (sRGB/UNORM) + BC5 (normal) + BC4 (CLI) `.etex` DDC | **`LIVE_INTEGRATED`** | `crates/engine_render/src/vulkan/textures.rs:500–560`, `resource_manager.rs:411–417`, `engine_assets::texture_bcn` |
| Alpha-coverage preserving mipmaps (masked foliage/grates) | **`LIVE_INTEGRATED`** | `crates/engine_render/src/texture_coverage.rs`, `textures.rs` |
| GPU blit mipmap generation for RGBA fallbacks | **`LIVE_INTEGRATED`** | `vulkan_helpers/textures_extra.rs:36–201` |
| 4K PBR texture cleanup on scene switch (M34 leak fix) | **`GPU_VERIFIED` (M34)** | `textures.rs::clear_managed_textures` now drains `extra_pbr_textures` (previously leaked ~1.2 GiB per scene switch!) |
| Virtual Texture page table / LRU / UDIM (`virtual_texture.rs`) | **`SCAFFOLD_ONLY`** | CPU simulation only (used by CLI bench & Editor Studio tab; never sampled in `SCENE_WGSL`) |
| Hardware Sparse Residency (`sparseResidencyImage2D`) | **`NOT_IMPLEMENTED`** | Supported on RTX 3060, no `vkQueueBindSparse` in codebase |
| BC3 / BC6H / BC7 / KTX2 / Basis Universal | **`NOT_IMPLEMENTED`** | Not in `Cargo.toml` or `resource_manager.rs` (M33 report overstated BC7 as runtime-verified; corrected here) |

## 2. Measured VRAM impact on RTX 3060 (M34)

Fixing the `extra_pbr_textures` and RTX `texture_images` retention leaks in `release_scene_gpu_resources` eliminated the +1.2 GiB/switch VRAM growth on real 4K GLB textures (`validate` cycle 0 village `7889 MiB` → cycle 1 village `7537 MiB`, zero leak under `VK_LAYER_KHRONOS_validation`).
