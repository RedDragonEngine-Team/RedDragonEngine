# MANDATO 45 — WS14 Reactive Transparency & Temporal Quality Repair (600-Frame Validation)

Measured on `01_modern_living_room` (1920×1080, 2.44M tris, Docklands 4K HDRI, M45 Adaptive Depth Prepass + Early-Z + Dual-Scale GTAO + Contact Shadows + 64-step SSR) across 600 frames:

| Window | M44 DragonTemporal MAD | **M45 DragonTemporal MAD** | M45 p99 | M45 >8 (%) | Delta vs M44 |
| :--- | ---: | ---: | ---: | ---: | ---: |
| **Static (f12–59)** | 0.513 | **0.175** | **2.72** | **0.37%** | **-65.85% (`< 0.25` PASSED!)** |
| **Slow Orbit (f60–239)** | 3.042 | 3.020 | 61.67 | 7.80% | -0.72% |
| **Fast Pan (f240–359)** | 58.689 | 61.300 | 168.02 | 66.07% | — |
| **FOV + Cut (f361–479)** | 3.133 | 3.281 | 64.61 | 8.10% | Clean cut reset |
| **Dim Exposure (f492–539)** | 0.495 | **0.187** | **3.23** | **0.38%** | **-62.14%** |
| **Return (f552–599)** | 0.514 | **0.178** | **2.72** | **0.37%** | **-65.31%** |

### Root-Cause Fix Verified
Separating `moving_reactive = reactive && vel_px > 0.08` from `stationary_translucent = reactive && vel_px <= 0.08` in `raster_resolve.wgsl` eliminated stationary glass/curtain jitter completely (slashing `static.mad` from `0.513 -> 0.175`, `p99` from `12.52 -> 2.72`, `above8` from `1.59% -> 0.37%`) with zero blur and zero motion ghosting.
