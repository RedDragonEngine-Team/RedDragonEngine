# MANDATO 34 — ReSTIR Direct Illumination & GI Report (WS10)

**Status**: **`SCAFFOLD_ONLY`** (CPU reservoir math + isolated `#[ignore]` compute shader test; not wired into the live Raster or Hardware RTX frame path).

## 1. Truthful audit

- `crates/engine_render/src/clustered_lighting.rs` implements reservoir structures, temporal/spatial reuse math, visibility validation helpers, and a standalone WGSL compute kernel tested only by an isolated `#[ignore]` test in `crates/engine_render/src/shader_vulkan_tests.rs:739`.
- Neither `render_frame.rs` (Raster — uses `LightCullingSystem` selecting up to 8 active local lights in `SceneUniforms`) nor `rtx_production.rs` (Hardware RTX — evaluates sun + 1 area + 1 point + 1 spot light per pixel) dispatches ReSTIR reservoir passes.
- The `restir_enabled` checkbox in the Editor Studio (`dragon_graphics_studio.rs`) controls only the studio's CPU preview state, not the live renderer; this is explicitly documented here without inflation.
- On the Night Lighting Stress showcase (`07_night_lighting_stress`, 8 dynamic lights + emissives), Raster evaluates all 8 dynamic lights in real time via `LightCullingSystem` + 3-tile local shadow atlas.
