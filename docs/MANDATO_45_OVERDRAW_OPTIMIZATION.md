# MANDATO 45 — Adaptive Depth Prepass & Overdraw Reduction (WS01)

| Scene (1920×1080 Native Raster Full) | M44 Final (`6af34cf`, Late-Z) | M45 (Depth Prepass + Hardware Early-Z) | Speedup |
| :--- | ---: | ---: | ---: |
| `01_modern_living_room` (2.44M tris, 1637 entities) | 18.736 ms (53.4 FPS) | **9.722 ms (102.9 FPS; best 9.355 ms / 106.9 FPS)** | **1.9×–2.0× faster** |
| `02_cozy_stone_house` (14.27M instanced tris, 483 entities) | 18.560 ms (53.9 FPS) | **10.019 ms (99.8 FPS)** | **1.85× faster** |
| `01_modern_living_room` (Live XeSS UQ 104) | 12.224 ms (81.8 FPS) | **8.378 ms (119.4 FPS)** | **1.46× faster** |

### Multi-Resolution Scaling (`01_modern_living_room`, Native Raster Full M45)
- **720p** (`1280×720`): **`5.444 ms`** (`183.7 FPS`, `p99 = 5.527 ms`, `Resolve = 0.942 ms`)
- **1080p** (`1920×1080`): **`8.802 ms`** (`113.6 FPS`, `p99 = 9.332 ms`, `Resolve = 1.913 ms`)
- **1440p** (`2560×1440`): **`15.825 ms`** (`63.2 FPS`, `p99 = 16.622 ms`, `Resolve = 3.267 ms`)
- **4K** (`3840×2160`): **`33.354 ms`** (`30.0 FPS`, `p99 = 33.441 ms`, `Resolve = 7.219 ms`)
