# MANDATO 34 — DragonTSR & Modular Upscaler Report (WS15 / WS16)

**Status**: DragonTSR GPU Reconstruction Shader (`PROD_TSR_RECONSTRUCT_WGSL`): **`IMPLEMENTED` / `VISUALLY_VERIFIED`** (in RTX reconstruction path; not yet wired into live Raster swapchain loop) · Modular Upscaler SDKs (DLSS / FSR / XeSS): **`NOT_IMPLEMENTED`** (zero fake/mock SDK claims).

## 1. Verified implementation & RTX 3060 measurements

- [`crates/engine_render/src/vulkan/rtx_production.rs`](../crates/engine_render/src/vulkan/rtx_production.rs) (`PROD_TSR_RECONSTRUCT_WGSL`, `render_frame_tsr_reconstructed`):
  - Renders jittered internal resolution (`Performance1Spp` RTX) and reconstructs to target output resolution with temporal history reprojection, neighborhood clamping, and controlled sharpening (`0.22`).
  - **Explicit separation of internal vs output resolution** (never conflated with frame generation):

| Scene (RTX 3060 baseline) | Profile | Output | Internal | GPU avg (ms) | GPU FPS | 1% low FPS |
| :--- | :--- | :--- | :--- | ---: | ---: | ---: |
| `interior` (2.38M tris) | TSR Quality (66.7%) | 2560×1440 | 1708×960 | 20.71 | 48.3 | 46.0 |
| `interior` (2.38M tris) | TSR Balanced (58%) | 2560×1440 | 1485×835 | 15.90 | 62.9 | 58.5 |
| `interior` (2.38M tris) | TSR Performance (50%) | 2560×1440 | 1280×720 | 12.08 | 82.8 | 75.3 |
| `interior` (2.38M tris) | TSR Performance (50%) | 3840×2160 | 1920×1080 | 26.64 | 37.5 | 36.4 |
| `village` (15.1M tris) | TSR Performance (50%) | 3840×2160 | 1920×1080 | 14.97 | 66.8 | 60.2 |
| `characters` (0.20M tris) | TSR Performance (50%) | 3840×2160 | 1920×1080 | 23.35 | 42.8 | 41.2 |

## 2. Known limits & WS16 truthfulness

- **Raster live loop**: `render_frame.rs` uses `raster_resolve.wgsl` (TAA/FXAA + render-scale upscaling) rather than `PROD_TSR_RECONSTRUCT_WGSL`; integrating DragonTSR directly into the Raster swapchain path with full motion-vector dilation and reactive/transparency masks remains **`PARTIAL`**.
- **WS16 (DLSS / FSR / XeSS)**: No proprietary vendor SDK binaries (NVIDIA Streamline/NGX, AMD FidelityFX SDK, Intel XeSS) are bundled or linked in the repository, so they are honestly classified **`NOT_IMPLEMENTED`**. DragonTSR remains 100% vendor-independent.
