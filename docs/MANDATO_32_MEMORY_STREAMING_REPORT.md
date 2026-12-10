# MANDATO 32 — Memory, Streaming & Large-World Residency Report (`WS26`)

**Machine-Readable Audit:** [`docs/benchmarks/mandato32/mandato32_realworld_benchmarks.json`](benchmarks/mandato32/mandato32_realworld_benchmarks.json) (`memory_unload_residency_audit`)

---

## 1. Real-Asset Scene Return-to-Baseline VRAM Residency Test (`WS26`)

To verify true GPU resource release rather than measuring only static averages, `--benchmark-mandato32` executes a live 3-stage transition across real 3D glTF + 2K PBR texture scenes on the RTX 5060 Ti:

| Stage | Active Real-World Scene & Resolution | Measured `DEVICE_LOCAL` VRAM | Delta vs Initial Baseline |
|---|---|---|---|
| **1. Initial Baseline** | `Apartment_Real3D` (`151,925` tris, 2K Poly Haven PBR) @ `1280×720` | **`652.863 MiB`** | `0.000 MiB` |
| **2. Heavy Peak Transition** | `Automotive_115K_Real3D` (`115,470` tris, `ToyCar` + `CesiumMilkTruck`) @ `2560×1440` | **`694.293 MiB`** | `+41.430 MiB` |
| **3. Return to Initial Scene & Resolution** | `Apartment_Real3D` @ `1280×720` | **`652.863 MiB`** | **`0.000 MiB` (`returned_to_baseline: true`)** |

**Finding:** `PersistentRtxEngine` and `VulkanRenderer` deterministically release previous resolution render targets (`hdr_fp16`, `albedo_fp16`, `history_a/b`, `gbuf_a/b`, `hit_positions`, `denoised_fp16`, `bgra_out`, `tsr_out_target`, `tsr_history_target`) and stale BLAS/TLAS buffers via `free_buffer_immediate` / deferred retirement, returning to the **exact initial byte footprint (`652.863 MiB`)** with zero progressive leak.

---

## 2. Streaming, Deduplication & Texture Lifecycle Summary

- **Zero Steady-State `device_wait_idle` Stalls:** Runtime PBR texture uploads in [`textures.rs`](../crates/engine_render/src/vulkan/textures.rs) synchronize via `wait_in_flight_graphics_fences()`; `render_frame.rs` automatically deduplicates material texture uploads by checking `self.material_textures.contains_key(mat_name)` before uploading.
- **Content-Hash Deduplication & LRU Eviction (`async_upload.rs`):** `DeduplicatedStreamingPool` + `UnifiedMemoryBudgetController` enforce hard VRAM residency budgets with angular+linear camera velocity prefetching (`evaluate_angular_linear_prefetch_priority`).
- **Derived Data Cache (`Saved/DDC/`):** Imported glTF embedded images are extracted once to `Saved/DDC/mandato32_gltf_textures/<asset_id>/` and reused across scene switches without re-decoding source `.glb` payloads.
- **Residual Open Work (`WS26`):** Live background-thread streaming of 8K Virtual Texture pages triggered by GPU feedback during fast large-world traversal remains `PARTIAL`.
