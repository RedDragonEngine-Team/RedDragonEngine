# MANDATO 34 — Visibility Buffer Report (WS03)

**Status**: **`NOT_IMPLEMENTED`** (helper math only in `meshlets.rs`; traditional forward PBR raster remains the active renderer and A/B reference).

## 1. Truthful audit

- `crates/engine_render/src/vulkan/raster_resolve.rs` and `raster_resolve.wgsl` are **not** a visibility buffer: they implement TAA/FXAA temporal resolve, upscaling, and compositing of `scene_color`, `depth`, `history`, `motion`, `ssr`, `hybrid`, and `vfx`.
- `crates/engine_render/src/meshlets.rs:298` contains only CPU pack/unpack helpers for `(instance_id, cluster_id, triangle_id)` and `shader_vulkan_tests.rs:1164` runs an isolated `#[ignore]` compute shader test.
- No triangle-ID `R32_UINT` / `R64_UINT` visibility render target, barycentric derivative reconstruction (`ddx`/`ddy` UV gradients), or material-resolve compute/fullscreen pass is wired into `render_frame.rs`.

## 2. Rationale & next steps

Mandato 34 prioritized fixing real production blockers first (the 9.2 GiB VRAM leak, EXR + Raster HDRI IBL, Vulkan validation, glTF instancing/rest-pose, live Raster PBR BRDFs, RTX descriptor/CPU optimization). A full visibility-buffer pipeline with analytical screen-space derivatives, alpha-masked primitive IDs, motion vectors, and editor picking is a dedicated multi-week architecture pass and is explicitly classified **`NOT_IMPLEMENTED`** here rather than faked with a placeholder ID buffer.
