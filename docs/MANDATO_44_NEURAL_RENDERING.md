# MANDATO 44 — Neural Rendering, Upscaling & Denoising (WS09 & WS10)

## Live Production Status
- **Intel XeSS-SR v2.0.2 (`libxess.dll`):** **`PRODUCTION_READY`** — Persistent per-frame Vulkan integration (`xess_probe.rs`, `raster_resolve.rs`) verified live in viewport at Ultra Quality (`104`, `1280×720 -> 1920×1080`, **`11.882 ms` / `84.2 FPS`**) and Quality (`103`, `1130×636 -> 1920×1080`, **`10.995 ms` / `91.0 FPS`**) with Khronos VVL `[0, 0, 0]`.
- **Native SVGF Temporal + Checkerboard Spatial Denoiser (`PROD_TEMPORAL_SVGF_WGSL`):** **`PRODUCTION_READY`** — Upgraded in M44 with checkerboard parity-aware cardinal-neighbor weighting (`0.90` vs `0.45` center on untraced parity pixels) and entity/depth/normal edge-stopping, delivering artifact-free 84.6 FPS RTX Hybrid output.
- **NVIDIA NRD (REBLUR/RELAX/SIGMA):** **`BLOCKED`** — Official NVIDIA NRD C++/Vulkan SDK is not installed on this workstation; native SVGF serves as the verified production denoiser.
- **NVIDIA DLSS Super Resolution & Ray Reconstruction:** **`BLOCKED`** — Official NVIDIA NGX / Streamline SDK and developer AppID are not present on this workstation (no unofficial DLLs or fake AppIDs used).
- **NVIDIA DLSS Frame Generation:** **`HARDWARE_UNSUPPORTED`** — Requires Ada Lovelace (RTX 40 series) or Blackwell (RTX 50 series) Optical Flow Accelerator; workstation GPU is Ampere RTX 3060 12 GB.
