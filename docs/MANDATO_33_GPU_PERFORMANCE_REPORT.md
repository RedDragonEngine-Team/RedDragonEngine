# MANDATO 33 — GPU Performance Report (`WS22`, `WS23`)

**Hardware**: `AMD Ryzen 9 9900X` · `64 GB RAM` · `NVIDIA GeForce RTX 5060 Ti 16 GB` · `Vulkan 1.4.357`  
**Host Contamination Status**: **`CONTAMINATED`** (`strata.exe` external user CUDA process held `14,785–15,824 MiB` VRAM and `3%–86%` GPU utilization; NEVER terminated per absolute constraint).  
**CSV / JSON**: [mandato33_large_scale_benchmarks.csv](file:///d:/Storage/Project/Engine/docs/benchmarks/mandato33/mandato33_large_scale_benchmarks.csv), [mandato33_full_suite_report.json](file:///d:/Storage/Project/Engine/docs/benchmarks/mandato33/mandato33_full_suite_report.json)

## 1. Large-Scale Real-Asset Native Offscreen Raster Benchmarks

| Scene Tier | Real Source Triangles | Resolution | Mode | Draw Calls | Avg GPU Time | Effective GPU FPS | Process VRAM | Host State |
| :--- | ---: | :--- | :--- | ---: | ---: | ---: | ---: | :--- |
| `01_urban_realistic` | `218,370` | `1920×1080` | Raster Ultra | — | `1.00 ms` | **`1002.1 FPS`** | — | `CONTAMINATED` |
| `03_automotive_scifi_showroom` | `175,026` | `1920×1080` | Raster Ultra | — | `0.89 ms` | **`1128.3 FPS`** | — | `CONTAMINATED` |
| `05_character_hero_studio` | `227,615` | `1920×1080` | Raster Ultra | `29` | `0.88 ms` | **`1130.1 FPS`** | — | `CONTAMINATED` |
| `1.67M_real_forest_cottage` | `1,676,278` | `1920×1080` | Raster Native | `399` | `3.13 ms` | **`319.4 FPS`** | `647.4 MiB` | `CONTAMINATED` |
| `1.67M_real_forest_cottage` | `1,676,278` | `2560×1440` | Raster Native | `399` | `4.58 ms` | **`218.5 FPS`** | `534.8 MiB` | `CONTAMINATED` |
| `1.67M_real_forest_cottage` | `1,676,278` | `3840×2160` | Raster Native | `399` | `30.47 ms` | **`32.8 FPS`** | `534.8 MiB` | `CONTAMINATED` |
| `5.02M_real_instanced_village` | **`5,028,834`** | `1920×1080` | Raster Native | `776` | `6.04 ms` | **`165.7 FPS`** | `534.8 MiB` | `CONTAMINATED` |
| `5.02M_real_instanced_village` | **`5,028,834`** | `2560×1440` | Raster Native | `776` | `8.73 ms` | **`114.5 FPS`** | `534.8 MiB` | `CONTAMINATED` |

## 2. Hardware RTX + DragonTSR Real-Asset Performance

| Scene | Real Triangles | Resolution | Mode | GPU Time | Effective FPS | Rays Traced |
| :--- | ---: | :--- | :--- | ---: | ---: | ---: |
| `03_automotive_scifi_showroom` + `.hdr` IBL | `175,026` | `1920×1080` | RTX Balanced + `RGBA16F` `.hdr` | `18.04–23.71 ms` | `42.2–55.4 FPS` | — |
| `04_forest_cottage_nature` + `.hdr` IBL | `1,676,278` | `1920×1080` | RTX Full-Res GI | `11.09 ms` (clean burst) | `90.2 FPS` | `13,649,162` |
| `04_forest_cottage_nature` + `.hdr` IBL | `1,676,278` | `2560×1440` | RTX + DragonTSR Quality (67%) | **`12.48 ms`** | **`80.1 FPS`** | — |
| `04_forest_cottage_nature` + `.hdr` IBL | `1,676,278` | `3840×2160` | RTX + DragonTSR Perf (50%) | **`16.92 ms`** | **`59.1 FPS`** | — |

## 3. Clean-Host Expectation

All timings above were recorded under heavy concurrent `strata.exe` contention (`86%` GPU util, `14.8–15.8 GB` VRAM occupied). On an uncontaminated RTX 5060 Ti, 4K Raster and RTX frame times will be significantly lower.
