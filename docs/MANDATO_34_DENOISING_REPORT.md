# MANDATO 34 — Temporal Denoising Report (WS12)

**Status**: Combined Albedo-Demodulated Temporal SVGF-Lite + Edge-Aware Spatial Filter (in Hardware RTX): **`VISUALLY_VERIFIED`** · Per-Component Separate Denoisers (diffuse GI / specular / shadows / AO) & Dedicated Reactive Masks: **`PARTIAL`**.

## 1. Verified implementation

- [`crates/engine_render/src/vulkan/rtx_production.rs`](../crates/engine_render/src/vulkan/rtx_production.rs) (`PROD_TEMPORAL_SVGF_WGSL`, `cs_temporal_svgf`) + [`svgf_reprojection.wgsl`](../crates/engine_render/src/vulkan/svgf_reprojection.wgsl):
  - **Albedo demodulation** (`rtx_production.rs:998–1005`): diffuse dielectric radiance is divided by albedo before denoising and remodulated in the resolve pass so 4K texture detail is preserved without blurring.
  - **Reprojection & disocclusion**: uses previous `view_proj`, world hit positions (`hit_positions`), and previous G-buffer normals/depth (`gbuf_a`/`gbuf_b` ping-pong) to reject disoccluded history.
  - **Variance-guided spatial filter**: runs directly on GPU after `cs_prod_rt`.
- **Measured RTX 3060 GPU cost** (1080p, from `baseline_rtx3060/benchmark_matrix.json`):
  - `interior`: **0.61 ms**
  - `village`: **0.46 ms**
  - `characters`: **0.58 ms**

## 2. Known limits

- All RT lighting components (diffuse GI, reflections, RT shadows, contact AO) are denoised in a single combined HDR buffer rather than separated into independent diffuse/specular/shadow/AO history channels.
- Dedicated per-pixel reactive/transparency masks for fast-moving particles/water/hair and multi-iteration à-trous wavelet passes remain **`PARTIAL`**.
