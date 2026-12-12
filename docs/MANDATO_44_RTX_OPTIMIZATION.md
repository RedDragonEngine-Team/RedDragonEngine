# MANDATO 44 — RTX RayQuery Grand Optimization (WS08)

## Measured Performance Transformation (`01_modern_living_room`, 1920×1080, 2.44M Triangles, RTX 3060 12 GB)

| Metric | M43 Plus Baseline (`d32085b`) | M44 Optimized (`f2ef48b`, 5× Alt Median) | Reduction | Target |
| :--- | ---: | ---: | ---: | :--- |
| **Pure RayQuery + SVGF Pass** | 19.699 ms | **11.471 ms** | **-41.77%** | >= 30% (PASSED!) |
| **Total GPU Frame Time (p50)** | 33.060 ms (30.2 FPS) | **11.703 ms (85.4 FPS)** | **-64.60% (2.82×)** | Stretch 45–60% (EXCEEDED!) |
| **Wasted Raster Pass Behind RTX** | 13.361 ms | **0.000 ms** | **-100%** | Eliminated |

## 5 Concrete GPU Optimizations Implemented
1. **Workgroup Shared-Memory Atomic Aggregation (`rtx_production.rs`):** Replaced ~8M/frame global `atomicAdd(&ray_counter[1], 1u)` in `sample_pbr_texture` and ~2M/frame per-pixel `atomicAdd(&ray_counter[0], ...)` with `var<private> local_tex_samples` + `var<workgroup> wg_rays / wg_tex` (155× fewer global atomics, uniform control flow before `workgroupBarrier()`).
2. **Fused RT Contact AO + Secondary GI Ray (`trace_secondary_with_dist`):** Reuses the primary cosine-hemisphere GI ray's exact `hit.t` (`smoothstep(0.04, 0.80, hit_t)`) for Contact AO, eliminating ~2M redundant AO rays/frame.
3. **Checkerboard-Adaptive Diffuse GI & Rough-Specular Tracing:** Enabled `checker_half_res` (`hdri_cfg.w = 1.0`) in `HybridRtxRealtime` (`Balanced` / `Performance1Spp`) for diffuse GI (22 m distance cap) and rough dielectrics (`roughness > 0.25 && metallic < 0.35`), while keeping mirrors/metals full-rate and `FullRtReference` full-resolution.
4. **Secondary-Bounce Direct Shadow Gating:** Skips redundant secondary-bounce shadow rays in checkerboard realtime mode while keeping 100% of primary direct RT shadows sharp.
5. **Eliminated Overwritten Raster Draws (`render_frame.rs`):** Guarded shadow atlas, sky, opaque, translucent, and particle raster draws with `!render_rtx` when `HybridRtxRealtime` owns 100% of the viewport.

## Multi-Scene RTX Hybrid 1080p Results (RTX 3060)
- `01_modern_living_room` (2.44M tris): **11.822 ms (84.6 FPS)**
- `05_reflective_glass_showroom` (2.00M tris): **5.253 ms (190.4 FPS)**
- `10_cornell_offscreen_gi`: **8.561 ms (116.8 FPS)**
- `11_two_rooms_door_closed`: **8.587 ms (116.5 FPS)**
- `12_two_rooms_door_open`: **7.794 ms (128.3 FPS)**
- `17_omnidirectional_point_shadows`: **6.529 ms (153.2 FPS)**
