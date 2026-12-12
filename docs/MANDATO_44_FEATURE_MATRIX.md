# MANDATO 44 — Honest Feature Verification Matrix

| Feature | Classification | Evidence |
| :--- | :--- | :--- |
| **Scalable 32-Probe / 16-Occluder 3-Bounce World-Space GI** | `PRODUCTION_READY` | `18_multistory_scalable_gi` (`6.18 ms`, visually verified, VVL `[0,0,0]`) |
| **Scalable 32-Light Direct & Area Lighting (6 shapes)** | `PRODUCTION_READY` | `16_many_lights_32_clustered` (`10.79 ms`, 28 lights visually verified) |
| **True 360° Dual-Paraboloid Omnidirectional Point Shadows** | `PRODUCTION_READY` | `17_omnidirectional_point_shadows` (`deg000..270`, `4.71 ms`, VVL `[0,0,0]`) |
| **RTX RayQuery Optimization (Workgroup Atomics + Fused GI/AO + Checkerboard SVGF + Skip Wasted Raster)** | `PRODUCTION_READY` | `-41.77%` pure RayQuery / `-64.60%` total GPU (`11.70 ms` / `85.4 FPS`, VVL `[0,0,0]`) |
| **Roughness-Adaptive SSR (64 -> 20 steps)** | `PRODUCTION_READY` | `05_reflective_glass_showroom`, `06_night_wet_neon_urban` (`6.24 ms`) |
| **Depth-Adaptive 4-Dir Dual-Scale GTAO + Contact Shadows** | `PRODUCTION_READY` | Resolve pass `-10.34%` (`2.118 -> 1.899 ms`) |
| **Live Intel XeSS-SR v2.0.2 (UQ 104 & Q 103)** | `PRODUCTION_READY` | `11.88 ms` (UQ 104) / `10.99 ms` (Q 103), 600f temporal, VVL `[0,0,0]` |
| **DragonTemporal M44 (600-frame validated)** | `LIVE_INTEGRATED` | `0.513` static MAD (target `< 0.25` blocked by 1.59% stationary reactive glass) |
| **NVIDIA NRD (REBLUR/RELAX/SIGMA)** | `BLOCKED` | Official SDK not installed on workstation |
| **NVIDIA DLSS-SR / DLSS-RR** | `BLOCKED` | Official NGX/Streamline SDK & AppID not present |
| **NVIDIA DLSS Frame Generation** | `HARDWARE_UNSUPPORTED` | RTX 3060 (Ampere) lacks Ada/Blackwell Optical Flow Accelerator |
| **30-Minute Sustained Soak Test** | `NOT_TESTED` | Deferred (short stability + 600f temporal + VVL verified) |
