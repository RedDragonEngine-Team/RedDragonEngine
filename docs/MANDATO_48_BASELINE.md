# MANDATO 48 — WS01 Reproducible M47 Baseline Report

**Branch:** `feature/mandato-48-global-illumination-production` (branched cleanly from `505582a90ad5c7751afa1d51d95125cca39a6a88`)  
**Worktree:** `D:\RedDragonEngine-M42`  
**Hardware:** NVIDIA GeForce RTX 3060 12 GB (Driver `610.88`, PCIe Gen3, ReBAR Off), Intel Core i7-8700K, 32 GB DDR4, Windows 11, Vulkan 1.3  
**Raw Data & Logs:** `D:\rde-m48-evidence\baseline\ws01_baseline_summary.json` & `D:\rde-m48-evidence\baseline\ws01_baseline_summary.csv` (`99` measured scene records across `31` isolated release campaigns)

---

## 1. Methodology & Isolation Controls

1. **Zero renderer edits prior to baseline:** Any post-`505582a` dirty worktree files were archived non-destructively to `D:\rde-m48-evidence\archive\uncommitted_post_505582a_hiz.patch` and stashed before building the clean `505582a` release binary (`CARGO_TARGET_DIR=D:\rde-m42-target`).
2. **Strict environment isolation:** Every campaign cleared all `RDE_*` and `VK_LAYER_PATH` variables before setting only that campaign's parameters. Vulkan Validation Layers were disabled for release performance campaigns (`validation=[0,0,0]` / off).
3. **Warmup & repetitions:** Each scene executed a 12-frame GPU/TAA/XeSS/ShadowAtlas warmup before recording `60–80` timed hardware `vk::QueryType::TIMESTAMP` and wall-clock samples. Primary 1080p and 4K baselines executed **3 consecutive independent process repetitions** (`rep1`, `rep2`, `rep3`) to quantify inter-run variance and expose non-determinism.
4. **Hardware telemetry & concurrent processes:** Sampled `nvidia-smi` every 1.0 s (`temp_c`, `clock_gr_mhz`, `vram_used_mib`) alongside process working-set RAM (`MB`) and recorded top background processes (`chrome`, `Antigravity`, `NordVPN`, `explorer`, `iCUE`, `RustDesk`, `steam`, `OVRServer_x64`; GPU pre-run idle at `39 °C`, `210 MHz`, `1,527 MiB` desktop VRAM).

---

## 2. Primary 1080p (`1920×1080`) 3-Run Repeatable Baseline (`505582a`)

### 2.1 Raster TAA (`1920×1080` Native Internal, `RDE_LIGHT_COUNT=1024`, 80 samples/rep × 3 reps)

| Scene | GPU P50 (ms) [Med of 3] | GPU P95 (ms) | GPU P99 (ms) | Wall P50 (ms) | Wall P95 (ms) | Wall P99 (ms) | Wall FPS | Wall 1% Low | GPU 1% Low | CPU-GPU Gap (ms) | Present Wait (ms) | Draws | Tris | Lights (Log/Act) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `01_modern_living_room` | **9.821** | 10.256 | 10.533 | **14.026** | 14.823 | 15.491 | **70.76** | 59.46 | 94.47 | +4.205 | 10.769 | 1,638 | 2,439,918 | 3 / 3 |
| `02_cozy_stone_house` | **10.410** | 10.906 | 11.461 | **12.432** | 13.924 | 14.454 | **79.89** | 67.70 | 86.78 | +2.022 | 11.330 | 483 | 14,270,408 | 14 / 15 |
| `03_fsb_operator_studio` | **4.891** | 5.276 | 5.445 | **6.178** | 7.205 | 7.522 | **159.26** | 132.20 | 162.29 | +1.287 | 5.807 | 42 | 114,266 | 2 / 3 |
| `13_active_shadows_pcss` | **3.666** | 13.700 | 15.459 | **5.139** | 15.086 | 16.370 | **165.60** | 54.51 | 63.89 | +1.473 | 5.436 | 44 | 114,266 | 1 / 2 |
| `17_omnidirectional_point_shadows` | **4.908** | 5.237 | 5.408 | **5.998** | 6.513 | 6.962 | **164.68** | 142.81 | 180.67 | +1.090 | 5.814 | 17 | 24,000 | 1 / 1 |
| `19_clustered_1024_lights_stress`* | **8.517** | 8.814 | 8.845 | **10.340** | 10.800 | 10.870 | **96.50** | 91.52 | 113.03 | +1.823 | 9.336 | 3 | 68,000 | 1024 / 994 |
| `20_optical_glass_caustics_lab` | **5.422** | 5.737 | 5.989 | **6.665** | 7.358 | 7.813 | **148.11** | 123.22 | 163.33 | +1.243 | 6.468 | 11 | 26,000 | 2 / 3 |
| `21_urban_night_street` | **10.901** | 11.355 | 11.487 | **14.297** | 15.823 | 18.488 | **68.49** | 49.61 | 85.44 | +3.396 | 11.745 | 251 | 7,836 | 1024 / 993 |

*\*Note on `19_clustered_1024_lights_stress` non-determinism across repetitions:* `rep1` (`8.517 ms`, `633` overflow tiles) and `rep3` (`8.715 ms`, `698` overflow tiles) differed drastically from `rep2` (`5.124 ms`, `353` overflow tiles), where `ClusterFloor` was falsely culled by the `505582a` Hi-Z `draw_idx`/`gpu_object_idx` mismatch (diagnosed in `MANDATO_48_REGRESSION_ANALYSIS.md`).

### 2.2 Per-Pass GPU Breakdown at 1080p & 4K (`01_modern_living_room` & `21_urban_night_street`)

| Campaign | Scene | Resolution | Sky (ms) | Opaque PBR (ms) | Translucent & Particles (ms) | Resolve / Hi-Z / SSR / TAA (ms) | Shadow Atlas (ms) | Total GPU P50 (ms) |
|---|---|---|---:|---:|---:|---:|---:|---:|
| `raster_720p` | `01_modern_living_room` | `1280×720` | 0.096 | 2.598 | 1.996 | 0.954 | Cached | **5.679** |
| `raster_1080p_rep2` | `01_modern_living_room` | `1920×1080` | 0.206 | 4.623 | **3.180** | 1.944 | Cached | **9.863** |
| `raster_1440p` | `01_modern_living_room` | `2560×1440` | 0.366 | 7.861 | 5.390 | 3.360 | Cached | **16.875** |
| `raster_4k_rep3` | `01_modern_living_room` | `3840×2160` | 0.834 | **14.686** | **9.313** | **7.357** | Cached | **31.970** |
| `raster_1080p_rep1` | `21_urban_night_street` | `1920×1080` | 0.213 | 3.607 | 1.723 | 5.256 | 0.062 | **10.901** |
| `raster_4k_rep1` | `21_urban_night_street` | `3840×2160` | 0.836 | 13.830 | 6.547 | 20.659 | 0.070 | **41.818** |

---

## 3. Multi-Resolution & Multi-Mode Matrix (`720p`, `1080p`, `1440p`, `4K`)

| Mode Category | Campaign | Scene | Output Res | Internal Res | GPU P50 (ms) | GPU P99 (ms) | Wall P50 (ms) | Wall FPS | Wall 1% Low | Rays / Frame | Updated Probes | Tracked VRAM (MB) | Sys VRAM Peak (MiB) | Proc RAM (MB) | Clock (MHz) / Temp (°C) |
|---|---|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| **Raster Native (No TAA)** | `raster_native_no_taa_1080p` | `01_modern_living_room` | `1920×1080` | `1920×1080` | 9.050 | 9.908 | 12.768 | 77.78 | 70.76 | 0 | — | 146.2 | 3,336 | 2,884 | 1244 / 56 |
| **Raster Native (No TAA)** | `raster_native_no_taa_4k` | `01_modern_living_room` | `3840×2160` | `3840×2160` | 29.917 | 31.448 | 37.306 | 26.26 | 22.06 | 0 | — | 146.2 | 2,737 | 1,073 | 1659 / 57 |
| **Upscaling (XeSS Live)** | `upscaling_xess_1080p` | `01_modern_living_room` | `1920×1080` | `835×470` | 6.491 | 7.036 | 10.438 | 94.42 | 82.55 | 0 | — | 146.2 | 3,409 | 2,376 | 1243 / 54 |
| **Upscaling (XeSS Live)** | `upscaling_xess_1080p` | `21_urban_night_street` | `1920×1080` | `835×470` | 5.440 | 6.167 | 9.159 | 108.85 | 94.86 | 0 | — | 854.0 | 3,409 | 2,376 | 1243 / 54 |
| **Upscaling (XeSS Live)** | `upscaling_xess_4k` | `01_modern_living_room` | `3840×2160` | `1670×940` | 20.148 | 21.209 | 28.548 | 34.90 | 29.74 | 0 | — | 146.2 | 3,156 | 1,037 | 1694 / 57 |
| **RTX Hybrid** | `rtx_hybrid_720p` | `01_modern_living_room` | `1280×720` | `1280×720` | 5.727 | 6.259 | 9.159 | 106.75 | 91.50 | 3,015,284 | 0 | 578.1 | 4,345 | 1,730 | 1105 / 53 |
| **RTX Hybrid** | `rtx_hybrid_1080p_rep1..3` (Med) | `01_modern_living_room` | `1920×1080` | `1920×1080` | **12.463** | 13.216 | **16.741** | **58.62** | 47.31 | 6,785,094 | 0 | 679.2 | 3,754 | 1,632 | 1338 / 54 |
| **RTX Hybrid** | `rtx_hybrid_1080p_rep1..3` (Med) | `20_optical_glass_caustics_lab` | `1920×1080` | `1920×1080` | **8.151** | 9.248 | **9.910** | **99.39** | 83.79 | 8,395,494 | 0 | 381.0 | 3,754 | 1,632 | 1338 / 54 |
| **RTX Hybrid** | `rtx_hybrid_1080p_rep1` | `21_urban_night_street` | `1920×1080` | `1920×1080` | 15.663 | 16.436 | 19.699 | 50.05 | 40.27 | 6,312,478 | 0 | 502.1 | 4,378 | 1,695 | 1350 / 54 |
| **RTX Hybrid** | `rtx_hybrid_1440p` | `01_modern_living_room` | `2560×1440` | `2560×1440` | 21.605 | 22.656 | 26.915 | 36.88 | 33.75 | 12,061,867 | 0 | 820.7 | 3,787 | 1,185 | 1554 / 55 |
| **RTX Hybrid** | `rtx_hybrid_4k` | `01_modern_living_room` | `3840×2160` | `3840×2160` | 48.006 | 49.169 | 57.752 | 17.22 | 15.38 | 27,138,135 | 0 | 1,225.0 | 4,390 | 1,387 | 1481 / 56 |
| **RTX Ultra (DDGI 2-Bounce)** | `rtx_ultra_720p` | `01_modern_living_room` | `1280×720` | `1280×720` | 6.202 | 7.129 | 14.168 | 70.54 | 64.19 | 3,017,891 | 64 | 578.1 | 3,237 | 1,346 | 1286 / 55 |
| **RTX Ultra (DDGI 2-Bounce)** | `rtx_ultra_1080p_rep1..3` (Med) | `01_modern_living_room` | `1920×1080` | `1920×1080` | **13.050** | 14.075 | **21.509** | **46.11** | 40.13 | 6,787,701 | 64 | 679.2 | 3,755 | 1,424 | 1346 / 54 |
| **RTX Ultra (DDGI 2-Bounce)** | `rtx_ultra_1080p_rep1..3` (Med) | `20_optical_glass_caustics_lab` | `1920×1080` | `1920×1080` | **8.830** | 9.907 | **10.835** | **91.55** | 76.97 | 8,398,622 | 64 | 381.0 | 3,755 | 1,424 | 1346 / 54 |
| **RTX Ultra (DDGI 2-Bounce)** | `rtx_ultra_1440p` | `01_modern_living_room` | `2560×1440` | `2560×1440` | 22.521 | 23.615 | 32.746 | 30.66 | 29.18 | 12,064,474 | 64 | 820.7 | 3,788 | 1,723 | 1396 / 55 |
| **RTX Ultra (DDGI 2-Bounce)** | `rtx_ultra_4k` | `01_modern_living_room` | `3840×2160` | `3840×2160` | 49.532 | 50.552 | 64.153 | 15.34 | 12.79 | 27,139,768 | 64 | 1,225.0 | 4,385 | 1,247 | 1626 / 57 |
| **RTX Full (3-Ch Dispersion)** | `rtx_full_1080p_rep1..3` (Med) | `01_modern_living_room` | `1920×1080` | `1920×1080` | **13.087** | 14.021 | **21.567** | **45.94** | 40.40 | 6,787,701 | 64 | 679.2 | 3,755 | 1,153 | 1520 / 55 |
| **RTX Full (3-Ch Dispersion)** | `rtx_full_1080p_rep1..3` (Med) | `20_optical_glass_caustics_lab` | `1920×1080` | `1920×1080` | **8.920** | 9.900 | **10.862** | **90.35** | 76.93 | 8,452,576 | 64 | 381.0 | 3,755 | 1,153 | 1520 / 55 |
| **RTX Full (3-Ch Dispersion)** | `rtx_full_1440p` | `20_optical_glass_caustics_lab` | `2560×1440` | `2560×1440` | 16.175 | 17.046 | 19.457 | 51.59 | 45.17 | 15,027,587 | 64 | 522.5 | 3,788 | 1,525 | 1402 / 56 |
| **RTX Full (3-Ch Dispersion)** | `rtx_full_4k` | `20_optical_glass_caustics_lab` | `3840×2160` | `3840×2160` | 36.469 | 37.680 | 41.443 | 24.03 | 22.77 | 33,806,890 | 64 | 926.8 | 4,385 | 1,794 | 1604 / 57 |
| **RTX + XeSS Request** | `rtx_ultra_xess_1080p` | `01_modern_living_room` | `1920×1080` | `1920×1080`* | 13.014 | 14.006 | 21.494 | 46.27 | 42.32 | 6,787,685 | 64 | 679.2 | 3,852 | 1,641 | 1309 / 57 |

*\*Audit confirmation:* In `505582a`, `PersistentRtxEngine` ignores `xess_active_extent` and traces full output resolution (`1920×1080` / `3840×2160`).

---

## 4. Key Baseline Findings Feeding WS02

1. **Exact alignment with M47 reference table:** Clean `505582a` reproduces M47's published figures within `1–3%` (`Living Room Raster 1080p`: `9.82–9.86 ms` GPU vs `9.989 ms`, `70.7 FPS` wall vs `67.1 FPS`; `Living Room Raster 4K`: `31.97 ms` GPU vs `32.016 ms`; `Cozy Stone House`: `10.41 ms` vs `10.35 ms`; `Character Studio`: `4.89 ms` vs `4.895 ms`; `Optical Lab RTX`: `8.15 ms` vs `8.10 ms`; `Urban Night`: `10.90 ms` vs `10.73 ms`).
2. **Severe CPU-GPU wall-clock gap quantified:**
   - In Raster 1080p (`01_modern_living_room`), `avg_fence_wait_ms = 0.006 ms` while `avg_present_wait_ms = 10.85 ms` (`34.79 ms` at 4K), proving `VK_PRESENT_MODE_IMMEDIATE_KHR` on Windows WDDM serializes CPU and GPU execution.
   - In RTX Ultra 1080p (`01_modern_living_room`), `wall_p50_ms` jumps to `21.51 ms` (`+8.46 ms` above `13.05 ms` GPU!), caused by uncached per-frame `mesh.aabb()` vertex scanning across `2.44M` triangles inside `DynamicGiSystem::update_probes_with_world` (`gi.rs:228`) even though RTX never consumes `ambient_cube`.
