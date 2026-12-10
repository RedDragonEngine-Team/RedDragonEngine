# MANDATO 33 — Vulkan Validation Layers Report (`WS26`)

**Status**: **`BLOCKED`** (LunarG Vulkan SDK / `VK_LAYER_KHRONOS_validation` not installed; requires interactive Windows Administrator UAC elevation — zero UAC bypass attempted per absolute constraints).

## 1. Live Host Verification (`vulkaninfo --summary`)

Executed read-only on `2026-12-10`:
- **Device**: `NVIDIA GeForce RTX 5060 Ti`
- **Vulkan API Version**: `1.4.357`
- **C:\VulkanSDK**: `NO_VULKAN_SDK_INSTALLED`
- **Active Instance Layers**:
  - `VK_LAYER_NV_optimus` (`1.4.357`)
  - `VK_LAYER_NV_present` (`1.4.357`)
  - `VK_LAYER_VALVE_steam_fossilize` (`1.4.303`)
  - `VK_LAYER_VALVE_steam_overlay` (`1.3.207`)
- **`VK_LAYER_KHRONOS_validation`**: **ABSENT**

## 2. Compensating Vulkan Safety Measures Verified Without Bypassing UAC

- All WGSL compute/graphics/ray-query shaders are compiled and validated strictly through `naga` -> SPIR-V (`compile_wgsl_to_spirv` / `compile_wgsl_to_spirv_rtx`) with compile-time layout assertions (`assert!(size_of::<ProdParamsGpu>() == 496)`).
- All Vulkan compute/graphics/SVGF/shadow/mesh-cluster shaders are exercised on the live RTX 5060 Ti via `cargo test --release -p engine_render -- --ignored`.
- Deferred GPU resource destruction (`clear_managed_textures`, `mem.defer_free_image`, `RtTextureImage::free`) was verified across 5 heavy 4K-textured scene switches and a 5-minute continuous soak with zero `VK_ERROR_DEVICE_LOST` or crashes.
- **Next Action for User**: Run the official LunarG Vulkan SDK installer with interactive UAC approval, then re-run `dragon_graphics_ultimate.exe` with `VK_INSTANCE_LAYERS=VK_LAYER_KHRONOS_validation` to unlock full Khronos sync/GPU-assisted validation.
