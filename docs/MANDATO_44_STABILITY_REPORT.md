# MANDATO 44 — Stability, Validation & Automated Test Report

- **Khronos Vulkan Validation Layers (`VK_ADD_LAYER_PATH=D:\rde-m42-evidence\vvl`, `RDE_VK_VALIDATION=1`):**
  - `01_modern_living_room` (Raster Full): **`[0, 0, 0]`** (0 errors, 0 warnings, 0 perf warnings)
  - `17_omnidirectional_point_shadows` (Dual-Paraboloid 360°): **`[0, 0, 0]`**
  - `01_modern_living_room` (RTX Hybrid Optimized): **`[0, 0, 0]`**
  - `01_modern_living_room` (Live Intel XeSS-SR UQ 104): **`[0, 0, 0]`**
- **Automated Test Suites:**
  - `cargo test --workspace --lib`: **100% PASSED (0 failures)** across all workspace crates (`engine_core`, `engine_render` 130/130, `engine_assets`, `engine_animation`, `engine_ai`, `engine_world`, `plugin_survival_horror`, etc.).
  - `cargo test -p engine_render -- --ignored --test-threads=1`: **31/31 Hardware Vulkan GPU tests PASSED (0 failures)** in 18.84s.
- **600-Frame Temporal Sequences:** Both `DragonTemporal M44` and `Live XeSS-SR UQ 104` completed all 600 frames (`1920×1080`) with zero crashes, zero GPU hangs, and zero memory leaks.
- **30-Minute Sustained Soak:** `NOT_TESTED` (explicitly reported per Mandato 44 §34).
