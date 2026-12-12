# MANDATO 45 — Stability, Validation & Automated Test Report (WS26)

- **Khronos Vulkan Validation Layers (`RDE_VK_VALIDATION=1`):**
  - `01_modern_living_room` (Adaptive Depth Prepass + Hardware Early-Z): **`[0, 0, 0]`**
  - `19_clustered_1024_lights_stress` (1,024-Light GPU Compute Tiled/Clustered Pass): **`[0, 0, 0]`**
  - `01_modern_living_room` (RTX Hybrid Optimized): **`[0, 0, 0]`**
  - `01_modern_living_room` (Live Intel XeSS-SR UQ 104): **`[0, 0, 0]`**
- **Automated Test Suites:**
  - `cargo test --workspace --lib`: **100% PASSED (0 failures)** across all workspace crates (`engine_render` 131/131, `engine_core`, `engine_assets`, `engine_animation`, `engine_ai`, `engine_world`, `plugin_survival_horror`, etc.).
  - `cargo test -p engine_render -- --ignored --test-threads=1`: **31/31 Hardware Vulkan GPU tests PASSED (0 failures)** in 2.46s.
- **600-Frame Temporal Stability:** Completed cleanly at 1920×1080 with `static.mad = 0.175` and zero crashes/leaks.
- **30-Minute Sustained Soak:** `NOT_TESTED` (explicitly disclosed).
