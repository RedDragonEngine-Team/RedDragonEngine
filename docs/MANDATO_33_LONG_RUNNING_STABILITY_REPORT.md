# MANDATO 33 — Long-Running Stability & Soak Report (`WS27`)

**Measured JSON**: [mandato33_full_suite_report.json](file:///d:/Storage/Project/Engine/docs/benchmarks/mandato33/mandato33_full_suite_report.json)  
**Reproducible Command**:
```powershell
target\release\dragon_graphics_ultimate.exe --mandato33-full-suite --user-assets-dir "C:\Users\Michele\Desktop\Asset 3D" --soak-minutes 5
```

## 1. Genuine 5-Minute Timed GPU Soak Results (Real User + CC0 Assets)

| Metric | Measured Value | Verdict |
| :--- | ---: | :--- |
| Requested Duration | `5.00 minutes` (`300.0 s`) | — |
| **Actual Wall-Clock Duration** | **`301.20 seconds`** (`5.02 min`) | **PASS** |
| **Continuous Frames Completed** | **`5,585`** (mixed Raster + Hardware RTX 720p) | **PASS** |
| **Full Real-Asset Scene Switches** | **`46`** (`01_urban` ↔ `02_apartment` ↔ `03_showroom`) | **PASS** |
| **HDR NaN / Inf Pixels Detected** | **`0`** | **PASS** |
| **Process VRAM (Start → Peak → End)** | **`620.70 → 1036.87 → 495.14 MiB`** | **PASS (Zero Leak)** |
| **Crashes / `VK_ERROR_DEVICE_LOST` / `OUT_OF_POOL_MEMORY`** | **`0`** | **PASS** |

## 2. Explicit Scope Honesty (`WS27`)

- **`5-Minute` Tier (`301.20 s`)**: **EXECUTED & PASSED**.
- **`30m`, `60m`, `4h`, `8h` Tiers**: **NOT EXECUTED IN THIS SESSION** — explicitly recorded in `unexecuted_long_tiers` and never claimed as PASS.
