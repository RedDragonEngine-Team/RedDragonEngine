# MANDATO 34 — Hardware Capability Matrix (WS00 / WS01 / WS26)

Detected automatically on 2026-12-10 (local) before any engine modification. Raw evidence:
[vulkaninfo_summary.txt](benchmarks/mandato34/hardware/vulkaninfo_summary.txt),
[vulkaninfo_full.txt](benchmarks/mandato34/hardware/vulkaninfo_full.txt) (104 KB), `nvidia-smi`, WMI (`Win32_*`).

> [!IMPORTANT]
> This is **not** the Mandato 33 machine (Ryzen 9 9900X / 64 GB / RTX 5060 Ti 16 GB). All RTX 5060 Ti numbers are a
> historical baseline only and are **not** directly comparable (different CPU, GPU, RAM, driver, asset set).

## 1. System

| Item | Detected value |
| :--- | :--- |
| OS | Windows 11 Home, build 26300 |
| CPU | Intel Core i7-8700K @ 3.70 GHz — 6 cores / 12 threads (Coffee Lake, 2017) |
| RAM | 32 GB (4 × 8 GB DDR4-2667), ~14 GB free at probe time |
| Disk C: (repo, target, DDC) | WD SN750-class NVMe 1 TB (`WDS100T3X0C`) — **only ~22 GB free** (target dir = 52 GB). Sequential write probe 1.0 GB/s (write-through, 1 GiB) |
| Disk D: (user assets, read-only) | Samsung 850 EVO 500 GB SATA SSD — 301 GB free. Read probe was OS-cache-hot (3.1 GB/s, not a real disk number; SATA limit ≈ 0.55 GB/s) |
| Disk E: | WD My Book USB HDD 2.8 TB — 1.95 TB free, write 145 MB/s |
| Rust | rustc 1.100.1 / cargo 1.100.1, `stable-x86_64-pc-windows-msvc` |
| Python | 3.11.0 (used only for read-only inventory tooling) |

> [!WARNING]
> The C: drive free space (≈22 GB) is the most constraining host resource: a full clean release build plus DDC
> output can exhaust it. No user data was deleted to free space; build artifacts are reused incrementally.

## 2. GPU

| Item | Value |
| :--- | :--- |
| Model | **NVIDIA GeForce RTX 3060** (GA106, deviceID `0x2504`) — **12 GB variant** (12288 MiB per `nvidia-smi`) |
| Vulkan heap 0 (DEVICE_LOCAL) | 11.83 GiB size, **11.08 GiB budget** (`VK_EXT_memory_budget`) |
| Heap 1 (host) | 15.98 GiB, budget 15.23 GiB |
| Heap 2 (ReBAR/BAR window) | 214 MiB (Resizable BAR **not** active — only the classic 256 MB BAR window) |
| VRAM in use by other processes at probe | 1352 MiB (desktop compositor, Chrome, Steam, Antigravity, ChatGPT, WhatsApp, iCUE, NordVPN…) |
| Driver | NVIDIA 610.88 (WDDM), CUDA UMD 13.3 |
| Vulkan | Instance 1.4.341, device apiVersion 1.4.341, conformance 1.4.3.3 |
| PCIe | Gen 3 link (CPU platform limit of Z370) |
| Clocks at idle probe | 1837 MHz graphics, 7501 MHz memory, 39 °C, 32 W / 170 W |
| `timestampPeriod` | 1 ns |

### 2.1 Feature / extension support (device)

| Capability | Supported | Used by engine today (Mandato 33 code) |
| :--- | :---: | :--- |
| `VK_KHR_ray_tracing_pipeline` (`rayTracingPipeline`) | ✅ | ❌ (engine uses ray **query** from compute) |
| `VK_KHR_ray_query` | ✅ | ✅ enabled when present |
| `VK_KHR_acceleration_structure` | ✅ (maxPrimitiveCount 536,870,911; maxInstanceCount 16,777,215) | ✅ |
| `VK_EXT_mesh_shader` / `VK_NV_mesh_shader` | ✅ (task+mesh, 256 verts / 256 prims) | ❌ — compute + indirect path used (portable) |
| Descriptor indexing (`runtimeDescriptorArray`, `partiallyBound`) | ✅ | ✅ (non-uniform sampled image indexing) |
| `bufferDeviceAddress` | ✅ | ✅ (RT path) |
| Sparse binding / `sparseResidencyImage2D` / `sparseResidencyBuffer` / aliased | ✅ (`residencyStandard2DBlockShape` = true, `residencyAlignedMipSize` = false) | ❌ (software page-table VT only) |
| Timeline semaphores (`timelineSemaphore`) | ✅ | ❌ not enabled at device creation (fence-based) |
| `synchronization2` | ✅ | ❌ not enabled |
| `VK_EXT_memory_budget` | ✅ | see Memory report |
| `VK_KHR_dynamic_rendering`, `VK_EXT_shader_object`, `VK_EXT_descriptor_buffer` | ✅ | ❌ |
| `VK_NV_ray_tracing_invocation_reorder` (SER) | ✅ (exposed by driver; Ampere has no HW reordering benefit) | ❌ |
| `VK_EXT_opacity_micromap` | ✅ (driver-exposed) | ❌ |
| `VK_KHR_cooperative_matrix`, `VK_EXT_shader_atomic_float`, `VK_KHR_shader_float16_int8`, `VK_KHR_fragment_shading_rate` | ✅ | ❌ |
| BC texture compression (`textureCompressionBC`) | ✅ | ✅ |
| ASTC LDR/HDR | ❌ | — |
| `samplerAnisotropy` | ✅ (16×) | ✅ |
| `shaderInt64`, `shaderFloat64` | ✅ | — |
| Max 2D image | 32768 | — |
| Max compute shared memory | 48 KiB | — |

### 2.2 Queue families

| Family | Count | Flags |
| :--- | :---: | :--- |
| 0 | 16 | GRAPHICS · COMPUTE · TRANSFER · SPARSE_BINDING |
| 1 | 2 | TRANSFER · SPARSE_BINDING (dedicated DMA) |
| 2 | 8 | COMPUTE · TRANSFER · SPARSE_BINDING (async compute) |
| 3 | 1 | TRANSFER · VIDEO_DECODE |
| 4 | 1 | TRANSFER · VIDEO_ENCODE |
| 5 | 1 | TRANSFER · OPTICAL_FLOW_NV |

The Mandato 33 renderer creates **one** queue (family 0). Async compute / dedicated transfer queues are available but unused.

### 2.3 Instance layers

| Layer | Present at probe | Notes |
| :--- | :---: | :--- |
| `VK_LAYER_KHRONOS_validation` | ❌ system-wide (no LunarG SDK, no registry entry) | **Obtained without elevation**: the official Khronos nightly build `Validation_Layers_Windows_64.zip` (GitHub `KhronosGroup/Vulkan-ValidationLayers`, release `nightly` 2026-12-10, SHA-256 `7B13263E…F15FA`) was extracted to the git-ignored `Saved/Tools/vvl/` and activated per-process with the documented loader variable `VK_ADD_LAYER_PATH`. No UAC prompt, no registry write, no system modification. See the Vulkan Validation Report. |
| `VK_LAYER_NV_optimus`, `VK_LAYER_NV_present` | ✅ | driver |
| `VK_LAYER_OBS_HOOK` (API 1.3), `VK_LAYER_VALVE_steam_overlay`, `VK_LAYER_VALVE_steam_fossilize`, `VK_LAYER_EOS_Overlay` | ✅ | implicit 3rd-party layers; may inject overhead → recorded as a contamination factor |

## 3. Concurrent load policy

`nvidia-smi` showed 28 graphics clients (browser, chat apps, launchers, two Antigravity instances). **No user process was
terminated.** Every benchmark records `nvidia-smi` before/after; a run is flagged **CONTAMINATED** when external VRAM use
exceeds 3000 MiB or GPU utilisation before the run exceeds 10 %.

## 4. Engineering consequences for Mandato 34

1. 12 GB VRAM (11.08 GiB budget, ~1.3 GiB taken by desktop apps) → engine budget profile `12GB` with a 15 % OS margin.
2. No Resizable BAR → host-visible device-local heap is only 214 MiB; streaming must use staging copies (no large BAR uploads).
3. i7-8700K is ~2× slower single-thread than the Ryzen 9 9900X baseline → CPU-side costs (scene cache, import, cooking) will be proportionally higher; CPU/GPU numbers are reported separately.
4. PCIe Gen3 halves host→device bandwidth vs the Mandato 33 machine (Gen4/5) → upload budgets lowered.
5. Mesh shaders, sparse residency and timeline semaphores are available but must remain behind feature detection with the existing compute/indirect, software-VT and fence fallbacks.
