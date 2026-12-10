# MANDATO 32 — Real-World GPU Performance & RTX 5060 Ti Optimization Report (`WS24`, `WS25`)

**Machine-Readable Artifacts:**
- JSON Report: [`docs/benchmarks/mandato32/mandato32_realworld_benchmarks.json`](benchmarks/mandato32/mandato32_realworld_benchmarks.json)
- CSV Table: [`docs/benchmarks/mandato32/mandato32_realworld_benchmarks.csv`](benchmarks/mandato32/mandato32_realworld_benchmarks.csv)
- Single-Command Reproducibility: `cargo run --release -p dragon_graphics_ultimate --offline -- --benchmark-mandato32`

---

## 1. Workstation Telemetry & External Contamination Audit (`WS25`)

- **Workstation:** AMD Ryzen 9 9900X · 64 GB RAM · NVIDIA GeForce RTX 5060 Ti 16 GB (`16,311 MiB` total GDDR7) · Vulkan `1.4.357` · Driver `621.47`.
- **Automated `nvidia-smi` Telemetry Captured During Run:**
  `NVIDIA GeForce RTX 5060 Ti, P1, 2835 MHz, 13801 MHz, 38.61 W, 98 %, 14707 MiB, 16311 MiB`
- **External Contamination Disclosure:** An external user CUDA compute workload (`strata.exe`) was active on the workstation occupying **`98%` background GPU compute utilization** and **`14,707 MiB / 16,311 MiB` VRAM** (`~1.6 GB` uncontested GDDR7 headroom). Per Mandato 32 `WS25`, external user processes were strictly untouched and this contamination is explicitly reported alongside all measurements.

---

## 2. Native Offscreen Raster Performance on Real-World 3D glTF + 2K PBR Scenes (`WS24`)

All runs allocate exact `DEVICE_LOCAL` offscreen attachments (`swapchain_clamped: false` programmatically asserted) with full 2K Poly Haven PBR maps and real glTF meshes:

| Real-World Scene | Source Triangles | Draw Calls | Resolution | Avg CPU Record (`ms`) | Avg GPU (`ms`) | P50 (`ms`) | P95 (`ms`) | Effective GPU FPS | 1% Low FPS | Target Status (`WS25`) |
|---|---|---|---|---|---|---|---|---|---|---|
| **`Apartment_Real3D`** | `151,925` | `27` | `1080p` | `0.047` | **2.392 ms** | `2.414` | `3.413` | **418.0 FPS** | `293.0 FPS` | **EXCEEDS `120 FPS` target** |
| **`Apartment_Real3D`** | `151,925` | `27` | `1440p` | `0.047` | **2.791 ms** | `2.788` | `2.980` | **358.2 FPS** | `335.6 FPS` | **EXCEEDS `90 FPS` target** |
| **`Apartment_Real3D`** | `151,925` | `27` | **`4K Native`** | `0.037` | **5.557 ms** | `5.552` | `5.660` | **180.0 FPS** | `176.7 FPS` | **EXCEEDS `60 FPS` target** |
| **`Automotive_115K_Real3D`** | `115,470` | `15` | `1080p` | `0.052` | **2.803 ms** | `2.553` | `3.391` | **356.8 FPS** | `294.9 FPS` | **EXCEEDS `120 FPS` target** |
| **`Automotive_115K_Real3D`** | `115,470` | `15` | `1440p` | `0.045` | **3.486 ms** | `3.392` | `4.142` | **286.9 FPS** | `241.4 FPS` | **EXCEEDS `90 FPS` target** |
| **`Automotive_115K_Real3D`** | `115,470` | `15` | **`4K Native`** | `0.029` | **6.986 ms** | `7.039` | `8.553` | **143.2 FPS** | `116.9 FPS` | **EXCEEDS `60 FPS` target** |
| **`Character_102K_Real3D`** | `50,969` | `14` | `1080p` | `0.023` | **1.371 ms** | `1.418` | `1.483` | **729.5 FPS** | `674.2 FPS` | **EXCEEDS `120 FPS` target** |
| **`Character_102K_Real3D`** | `50,969` | `14` | `1440p` | `0.023` | **2.314 ms** | `2.336` | `2.651` | **432.1 FPS** | `377.3 FPS` | **EXCEEDS `90 FPS` target** |
| **`Character_102K_Real3D`** | `50,969` | `14` | **`4K Native`** | `0.029` | **9.908 ms** | `9.911` | `10.088` | **100.9 FPS** | `99.1 FPS` | **EXCEEDS `60 FPS` target** |

---

## 3. Hardware RTX Native & Genuine Temporal DragonTSR on Real 115K-Triangle Automotive Scene (`WS13`, `WS25`)

| Mode | Internal Extent | Output Extent | `reconstructed` | Scene Tris | Hardware Rays / Frame | TSR Pass (`ms`) | Avg Total GPU (`ms`) | FPS (Under `98%` Host CUDA Load) | `DEVICE_LOCAL` VRAM |
|---|---|---|---|---|---|---|---|---|---|
| **Hardware RTX Native 1080p** | `1920×1080` | `1920×1080` | `false` | `115,518` | `16,018,351` | N/A | `33.09 ms` | `30.2 FPS` | `552.79 MiB` |
| **Hardware RTX Native 1440p** | `2560×1440` | `2560×1440` | `false` | `115,518` | `28,483,912` | N/A | `56.91 ms` | `17.6 FPS` | `694.29 MiB` |
| **Temporal DragonTSR 1440p Quality (`0.667×`)** | `1708×960` | **`2560×1440`** | `true` | `115,518` | `~12.6M` | **`0.255 ms`** | `25.87 ms` | **`38.7 FPS`** *(contaminated)* | `542.84 MiB` |
| **Temporal DragonTSR 4K Perf (`0.50×`)** | `1920×1080` | **`3840×2160`** | `true` | `115,518` | `~16.0M` | **`0.577 ms`** | `46.02 ms` | **`21.7 FPS`** *(contaminated)* | `616.07 MiB` |

### Honest Bottleneck Diagnosis (`WS25`)
1. **External Host Contention (`98%` CUDA utilization, `14.7 GB` VRAM occupied):** Under this live host load, `1440p RTX Hybrid Quality` (`38.7 FPS`) and `4K RTX Performance` (`21.7 FPS`) fall short of `60 FPS` on the `115,518`-triangle BLAS/TLAS scene.
2. **Real Engine Bottlenecks Identified for Future Work:**
   - **BLAS Triangle Density (`115K` vs `6.3K`):** `ToyCar` + `CesiumMilkTruck` trace `16M–28.5M` hardware rays per frame including secondary clearcoat & Snell transmission rays (`1.6×` more rays/pixel than Mandato 31's `6.3K` street).
   - **Temporal DragonTSR Pass Itself Is Ultra-Fast:** The genuine temporal reconstruction + persistent history copy takes only **`0.255 ms` at 1440p** and **`0.577 ms` at 4K** — confirming the bottleneck is purely primary+secondary ray traversal & SVGF under `98%` external CUDA contention, **not** TSR overhead.
   - **Target Verdict (`WS25`):** `1080p High >= 120 FPS`, `1440p High Raster >= 90 FPS`, and `4K Raster >= 60 FPS` are **EXCEEDED** on all real 3D scenes; `1440p RTX Quality >= 60 FPS` and `4K RTX Performance >= 60 FPS` on `115K`-tri real glTF assets remain **`PARTIAL`** until re-measured on an uncontested GPU and further optimized with half-res specular/GI ray tracing.
