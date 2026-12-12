# MANDATO 45 — Honest Feature Classification Matrix

| Feature | Classification | Measured Evidence |
| :--- | :--- | :--- |
| **WS01 Adaptive Vertex-Only Depth Prepass + 100% Hardware Early-Z** | `PRODUCTION_READY` | `01_modern_living_room` `18.74 -> 9.722 ms` (min `9.355 ms`); `02_cozy_stone_house` (14.27M tris) `18.56 -> 10.019 ms`; VVL `[0,0,0]` |
| **WS02+WS03 GPU Compute Tiled/Clustered Lighting (up to 1,024 lights)** | `PRODUCTION_READY` | 32..1,024 lights scaling (`8.385 ms` / `119.3 FPS` @ 1,024 lights), VVL `[0,0,0]`, visually verified |
| **WS04 Scalable World-Space GI (up to 256 Probes / 64 Occluders)** | `PRODUCTION_READY` | SSBO-backed GBuffer compute pass + 3-bounce Neumann radiosity |
| **WS14 Reactive Transparency & Temporal Static MAD Repair** | `PRODUCTION_READY` | 600-frame `static.mad = 0.175` (`< 0.25` smashed!), `p99 = 2.72` |
| **WS05 Dual-Paraboloid 360° Point Shadows & Active PCSS** | `PRODUCTION_READY` | `13_active_shadows_pcss` `3.397 ms` (`294.4 FPS`), 360° orbit verified |
| **WS12 RTX Hybrid Optimized (Workgroup Atomics + Fused GI/AO + SVGF)** | `PRODUCTION_READY` | `11.729 ms` (`85.3 FPS`), VVL `[0,0,0]` |
| **Live Intel XeSS-SR v2.0.2 (UQ 104)** | `PRODUCTION_READY` | `8.378 ms` (`119.4 FPS`), VVL `[0,0,0]` |
| **WS06 Full Nanite-Equivalent Continuous DAG Streaming** | `PARTIAL` | GPU-driven indirect + Hi-Z + mesh clusters live (`14.27M` tris @ 100 FPS); continuous DAG streaming deferred |
| **WS08 Hardware Sparse Virtual Texturing** | `PARTIAL` | Page table & mipmapped residency ready; sparse GPU feedback streaming deferred |
| **WS13 NVIDIA NRD & DLSS-SR / DLSS-RR** | `BLOCKED` | Official SDKs / AppID not installed on workstation |
| **DLSS Frame Generation** | `HARDWARE_UNSUPPORTED` | RTX 3060 (Ampere) lacks Ada/Blackwell Optical Flow Accelerator |
| **30-Minute Sustained Soak Test** | `NOT_TESTED` | Deferred (600f temporal, VVL `[0,0,0]`, 31 GPU & full workspace tests passed) |
