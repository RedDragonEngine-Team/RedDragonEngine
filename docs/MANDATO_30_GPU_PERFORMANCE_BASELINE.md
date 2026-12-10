# MANDATO 30 — Native Offscreen GPU Performance Baseline (§2, §25)

**Machine-Readable Artifacts:**
- JSON Report: [`docs/benchmarks/mandato30/mandato30_offscreen_gpu_benchmarks.json`](../docs/benchmarks/mandato30/mandato30_offscreen_gpu_benchmarks.json)
- CSV Table: [`docs/benchmarks/mandato30/mandato30_offscreen_gpu_benchmarks.csv`](../docs/benchmarks/mandato30/mandato30_offscreen_gpu_benchmarks.csv)

---

## 1. Reference Workstation & Vulkan Capabilities

| Parameter | Measured Hardware Value |
|---|---|
| **CPU** | AMD Ryzen 9 9900X 12-Core Processor |
| **System RAM** | 63.6 GB DDR5 |
| **GPU** | NVIDIA GeForce RTX 5060 Ti (`DiscreteGPU`, Vendor `0x10DE`) |
| **Dedicated VRAM** | `16,050 MiB` (`16 GB` GDDR7) |
| **Vulkan API / Driver** | Vulkan `1.4.357` · NVIDIA Raw Driver `2605432832` (`621.47`) · `timestamp_period_ns = 1.0` |
| **Hardware Extensions** | `VK_KHR_ray_query = true` · `VK_KHR_acceleration_structure = true` · `VK_KHR_ray_tracing_pipeline = true` · `VK_EXT_mesh_shader = true` · `bufferDeviceAddress = true` |
| **Validation Layers** | `false` during performance runs (ensuring uncontaminated hardware timings; host LunarG SDK install also pending Windows Admin UAC) |

---

## 2. Elimination of Swapchain Clamping (`benchmark_offscreen_raster_native`)

In prior mandates, `--benchmark-gpu` resized a windowed `VkSwapchainKHR` attached to a `1440 × 860` desktop window, causing Windows Vulkan `currentExtent` to clamp higher resolutions (`1080p`, `1440p`, `4K`) to the window surface size.

In **Mandato 30 (`WS01a` / `WS18`)**, `VulkanRenderer::benchmark_offscreen_raster_native` allocates dedicated `DEVICE_LOCAL` offscreen color (`COLOR_ATTACHMENT | TRANSFER_SRC | SAMPLED`) and `D32_SFLOAT` depth targets at the **exact requested pixel dimensions**, programmatically asserting `actual_width == req_w && actual_height == req_h` (`swapchain_clamped == false`).

### 2.1 Native Offscreen Raster Scaling — Mediterranean Urban Street (`Ultra` Profile)

| Resolution | Requested | Actual Target | `swapchain_clamped` | Pixels Shaded | Draw Calls | Avg GPU (`ms`) | P50 (`ms`) | P95 (`ms`) | P99 (`ms`) | Effective GPU FPS | 1% Low GPU FPS | Avg CPU Record (`ms`) |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| **720p** | `1280×720` | `1280×720` | `false` | `921,600` | `346` | **0.714 ms** | `0.714` | `0.720` | `0.722` | **1,400.0 FPS** | `1,385.6 FPS` | `0.033 ms` |
| **1080p** | `1920×1080` | `1920×1080` | `false` | `2,073,600` | `346` | **1.488 ms** | `1.420` | `1.730` | `1.958` | **672.0 FPS** | `510.8 FPS` | `0.036 ms` |
| **1440p** | `2560×1440` | `2560×1440` | `false` | `3,686,400` | `346` | **2.501 ms** | `2.340` | `3.097` | `3.173` | **399.8 FPS** | `315.1 FPS` | `0.036 ms` |
| **4K UHD** | `3840×2160` | `3840×2160` | `false` | `8,294,400` | `346` | **5.274 ms** | `5.284` | `5.988` | `6.107` | **189.6 FPS** | `163.7 FPS` | `0.038 ms` |

> [!NOTE]
> **Scientific Monotonicity Check:** Moving from `720p` (`0.92M` px) → `1080p` (`2.07M` px, `2.25×` pixels) scales GPU time `2.08×` (`0.714 → 1.488 ms`). Moving from `1080p` → `4K` (`8.29M` px, `4.00×` pixels) scales GPU time `3.54×` (`1.488 → 5.274 ms`), confirming genuine pixel-bound native 4K execution with zero OS window clamping.

---

## 3. Native Offscreen Hardware RTX Production Scaling (`1-SPP Ray Query + SVGF Temporal`)

Measured via `PersistentRtxEngine::render_frame_device_local` (`VK_KHR_ray_query` + `VK_KHR_acceleration_structure` + Temporal SVGF-lite + FP16 HDR AgX Resolve) on `Mediterranean Urban Street` (`6,324` BLAS/TLAS scene triangles):

| Resolution | Exact Target | Pixels | Hardware Rays Traced / Frame | RayQuery (`ms`) | Temporal SVGF (`ms`) | HDR Resolve (`ms`) | Avg Total GPU (`ms`) | P95 (`ms`) | Effective GPU FPS | 1% Low FPS | `DEVICE_LOCAL` VRAM (`MiB`) |
|---|---|---|---|---|---|---|---|---|---|---|---|
| **720p** | `1280×720` | `921,600` | `4,271,901` | `1.558` | `0.207` | `0.068` | **1.895 ms** | `2.114` | **527.6 FPS** | `456.0 FPS` | `90.96 MiB` |
| **1080p** | `1920×1080` | `2,073,600` | `9,617,964` | `3.958` | `0.432` | `0.121` | **4.272 ms** | `4.902` | **234.1 FPS** | `198.1 FPS` | `192.03 MiB` |
| **1440p** | `2560×1440` | `3,686,400` | `17,102,206` | `6.401` | `1.105` | `2.968` | **10.813 ms** | `11.536` | **92.5 FPS** | `86.3 FPS` | `333.53 MiB` |
| **4K UHD** | `3840×2160` | `8,294,400` | `38,492,563` | `14.628` | `18.373` | `7.053` | **36.273 ms** | `43.291` | **27.6 FPS** | `22.8 FPS` | `737.83 MiB` |

---

## 4. Graphics Profile Scaling @ Native 1080p Offscreen (`1920×1080`)

| Profile | Avg GPU (`ms`) | P50 (`ms`) | P95 (`ms`) | P99 (`ms`) | Effective GPU FPS | 1% Low FPS |
|---|---|---|---|---|---|---|
| **Low** | `0.883 ms` | `0.883` | `0.889` | `0.890` | **1,132.9 FPS** | `1,123.3 FPS` |
| **High** | `1.374 ms` | `1.310` | `1.605` | `1.709` | **727.8 FPS** | `585.1 FPS` |
| **Ultra** | `1.517 ms` | `1.424` | `1.835` | `2.062` | **659.2 FPS** | `484.9 FPS` |
| **Cinematic** | `1.525 ms` | `1.427` | `1.844` | `2.188` | **655.9 FPS** | `457.1 FPS` |
| **RTX Hybrid (1-SPP HW RT)** | `4.272 ms` | `4.120` | `4.902` | `5.048` | **234.1 FPS** | `198.1 FPS` |

---

## 5. Geometry Scaling: Real GPU Rasterized Tiers & 100M Virtual Geometry DAG

### 5.1 Real Brute-Force Submitted Triangles @ Native 1080p Offscreen (`1920×1080`)

| Tier | Active Entities | Draw Calls | Actually Submitted GPU Triangles | Avg GPU (`ms`) | P95 GPU (`ms`) | Effective GPU FPS |
|---|---|---|---|---|---|---|
| **100K Tier** | `134` | `134` | `101,389` | **0.672 ms** | `0.674 ms` | **1,487.9 FPS** |
| **500K Tier** | `654` | `654` | `500,749` | **1.005 ms** | `1.012 ms` | **995.4 FPS** |
| **1M Tier** | `1,306` | `1,306` | `1,001,485` | **1.579 ms** | `1.929 ms` | **633.5 FPS** |
| **2M Tier** | `2,610` | `2,584` | `1,982,989` | **2.771 ms** | `3.347 ms` | **360.9 FPS** |

### 5.2 DragonGeometry Ultra — Crack-Free Cluster DAG Accounting (`1M` → `100M` Source Triangles)

Separating **Source Geometry**, **Resident Streamed Geometry**, **LOD-Cut Selected Geometry** (`max_error_px = 1.5` @ 1080p), and **Post-Cone/Hi-Z Rasterized Geometry** (`meshlets.rs`):

| Scene Tier | Source Triangles | Resident Triangles | Visible LOD-Cut Triangles | Final Rasterized Triangles | Reduction Ratio | DAG Cut Eval (`ms`) |
|---|---|---|---|---|---|---|
| **1M Source** | `1,000,000` | `128,000` | `24,000` | **24,000** | `97.60%` culled/simplified | `0.019 ms` |
| **10M Source** | `10,000,000` | `1,280,000` | `191,000` | **191,000** | `98.09%` culled/simplified | `0.003 ms` |
| **50M Source** | `50,000,000` | `6,400,000` | `457,000` | **457,000** | `99.09%` culled/simplified | `0.010 ms` |
| **100M Source** | `100,000,000` | `12,800,000` | `657,000` | **657,000** | **99.34% culled/simplified** | `0.017 ms` |

Because `657,000` post-DAG triangles require only **~1.15 ms GPU** at 1080p on the RTX 5060 Ti (interpolated between our measured `500K @ 1.005 ms` and `1M @ 1.579 ms` tiers), the Cluster DAG cut brings a **100-million source-triangle instanced scene** well inside a 600+ FPS GPU raster budget.
