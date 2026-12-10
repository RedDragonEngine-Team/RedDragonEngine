# MANDATO 34 — Editor Integration & Debug Views Report (WS24 / WS30 / WS31)

**Status**: Live Dragon Graphics Studio Controls & 20 Real Viewport Debug Views: **`EDITOR_READY`** · DragonVault Asset Browser: **`IMPLEMENTED`** · Remaining Simulated Studio Tabs (CPU VT/DDGI/PathTracer previews): **`PARTIAL`**.

## 1. Mandato 34 real live Editor upgrades (`WS30` / `WS31`)

Audit (`WS00`) found that `sync_to_render_settings` in `dragon_graphics_studio.rs` only synced 5 fields and mapped `MotionVectors`/`Overdraw` onto unrelated modes (`FalseColor`/`LightComplexity`). Mandato 34 upgraded [`crates/engine_editor/src/dragon_graphics_studio.rs`](../crates/engine_editor/src/dragon_graphics_studio.rs) and [`crates/engine_editor/src/app/windows.rs`](../crates/engine_editor/src/app/windows.rs) with `sync_with_renderer(&mut self, renderer: &mut VulkanRenderer)`:

| Control in Dragon Graphics Studio | Live effect in `VulkanRenderer` |
| :--- | :--- |
| **All 20 `ViewportMode` Debug Views** (Lit, Unlit, Wireframe, LightingOnly, Normals, Depth, GiOnly, AoOnly, BaseColor, Metallic, Roughness, DirectLighting, LightComplexity, IndirectDiffuse, IndirectSpecular, ShadowVisibility, EmissiveOnly, VolumetricLighting, HdrLuminance, FalseColor) | Written directly to `renderer.settings.view_mode` and rendered from real GPU shader buffers |
| **A/B Split Compare + Divider Slider** | Written directly to `renderer.settings.ab_comparison` |
| **Adaptive Quality Target FPS** (`Off`, 30, 45, 60, 90, 120, 144) | Written directly to `renderer.settings.raster_target_fps` (drives `AdaptiveQualityController`) |
| **HDRI IBL Toggle, Rotation°, Light/BG/Spec/Diff Intensity, Live `.exr`/`.hdr` Path Load & Clear** | Calls `renderer.load_hdri_environment` / `clear_hdri_environment` and updates `RenderSettings` live |
| **Exposure (EV) & ToneMapper & RTX Half-Res GI** | Written directly to `renderer.settings` |
| **Live GPU & `VK_EXT_memory_budget` Telemetry Bar** | Reads live `renderer.gpu_name`, `rt_hw_enabled`, `device_local_usage_mib()`, and `vram_budget_profile()` (`Tier12Gb`, etc.) every frame |

## 2. Truthful inventory of remaining non-live studio items

- Tabs 3 (DDGI probe preview / ReSTIR checkbox), 5 (3-cascade ocean), 6 (terrain), and 8 (VT page-table benchmark) still render CPU-side diagnostic previews for technologies that are `SCAFFOLD_ONLY` in the main renderer.
- Debug views for `Meshlets`, `Visibility buffer`, `VT pages / missing pages`, `Shadow pages`, `DDGI probes`, `Denoiser confidence`, and `TSR reactive masks` are **`NOT_IMPLEMENTED`** in the main rasterizer because their underlying GPU passes are not yet live.
- `engine_editor` compiles cleanly in release mode (`cargo build --release -p engine_editor --offline` PASS).
