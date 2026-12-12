# MANDATO 44 — M43 Plus (`d32085b`) Baseline & Forensic Rendering Audit (WS00)

Fresh `--release` baseline captured on commit `d32085b` on NVIDIA GeForce RTX 3060 12 GB (`1920×1080`, `D:\rde-m44-evidence\baseline_m43_plus\`):

| Path (`01_modern_living_room`, 2.44M tris) | GPU p50 (ms) | GPU FPS | Key Pass Bottleneck |
| :--- | ---: | ---: | :--- |
| Raster Full (`d32085b`) | 15.990 ms | 62.5 FPS | `opaque_pbr_lighting = 10.148 ms`, `translucent = 3.556 ms`, `resolve/SSR/GTAO/TAA = 2.118 ms` |
| Live XeSS-SR UQ 104 (`1280×720 -> 1080p`) | 11.618 ms | 86.1 FPS | `xess + resolve = 4.404 ms` |
| RTX Hybrid Realtime (`d32085b`) | 33.060 ms | 30.2 FPS | `rtx_rayquery = 19.699 ms` + **`13.36 ms` wasted overwritten raster draws** |

### Forensic Root Causes Identified
1. **RTX Hybrid Wasted Raster Pass:** `render_frame.rs` executed the shadow atlas + 2.44M-triangle raster pass even when `render_rtx == true` immediately overwrote 100% of the swapchain via `cmd_copy_buffer_to_image`.
2. **RTX RayQuery Global Atomic Storm & Redundant AO Rays:** `sample_pbr_texture` executed global `atomicAdd(&ray_counter[1], 1u)` (~8M/frame), `cs_prod_rt` executed per-pixel `atomicAdd(&ray_counter[0], ...)` (~2M/frame), and a separate 0.80 m AO ray ran immediately before the cosine-hemisphere GI ray.
3. **Scalability Caps:** Hard limits of `8` local lights, `8` GI probes, `4` GI occluders, and camera-target aimed Point light shadows.
4. **Asset Inventory Verified:** `D:\materiale-per-engine` verified intact (8,023 files, read-only).
