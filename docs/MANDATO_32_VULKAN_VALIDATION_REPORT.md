# MANDATO 32 — Vulkan Validation & Graphics Correctness Report (`WS28`)

---

## 1. Host `VK_LAYER_KHRONOS_validation` Status

- **Host Vulkan Runtime:** Vulkan `1.4.357` · NVIDIA Driver `621.47` (Windows 11).
- **Registered Explicit Layers:** `VK_LAYER_KHRONOS_validation` is **not installed** in the host Windows registry (`HKLM\SOFTWARE\Khronos\Vulkan\ExplicitLayers`) because the official LunarG Vulkan SDK installer requires interactive Windows Administrator UAC elevation.
- **Compliance Status:** **`BLOCKED` (Host Windows Admin UAC Required)**. Zero privilege bypasses were attempted and zero validation-layer outputs were fabricated.

---

## 2. Programmatic Correctness & Barrier Audit Performed Across Mandato 32 Changes

Even while external Khronos layer execution remains `BLOCKED`, every new Mandato 32 Vulkan resource and compute pass was statically and runtime-audited:

1. **Genuine Temporal DragonTSR Barriers (`rtx_production.rs`, `WS13`)**:
   - `tsr_out_target` (`STORAGE_BUFFER | TRANSFER_SRC`) and `tsr_history_target` (`STORAGE_BUFFER | TRANSFER_DST`) are recreated together on resolution change, freeing old `AllocatedBuffer` allocations deterministically before allocating new ones and in `PersistentRtxEngine::destroy()`.
   - Explicit `SHADER_WRITE -> TRANSFER_READ` `vk::BufferMemoryBarrier` (`COMPUTE_SHADER -> TRANSFER`) separates `cs_prod_tsr_reconstruct` from the persistent history copy `vkCmdCopyBuffer(high_buf -> hist_buf)`.
   - `reset_temporal_history()` invalidates `tsr_history_valid = false`, preventing stale cross-scene history reads after scene switches or camera cuts.
2. **Automatic Raster PBR Texture Uploads (`render_frame.rs`, `WS03`/`WS06`)**:
   - Uploads are batched once per newly visible textured material via `load_material_pbr_maps_batch_with_project_root`, synchronized with in-flight graphics fences rather than `device_wait_idle`, and roll back to `pending_material_maps` on error.
3. **SPIR-V Static Validation (`naga`)**:
   - All 4 RTX production compute shaders (`PROD_RT_WGSL` with Snell transmission + ClearCoat, `PROD_TEMPORAL_SVGF_WGSL` with variance-guided à-trous, `PROD_HDR_RESOLVE_WGSL`, and the upgraded 5-binding temporal `PROD_TSR_RECONSTRUCT_WGSL`) pass strict `naga` SPIR-V validation (`test_production_rtx_device_local_shaders_compile_spirv`).
4. **Performance vs Validation Separation:** All Mandato 32 benchmarks executed with validation layers disabled (`validation_layers_active: false`).
