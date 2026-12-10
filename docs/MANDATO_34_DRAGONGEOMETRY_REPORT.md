# MANDATO 34 — DragonGeometry Report (WS02 / WS04)

**Status**: GPU-Driven Compute Culling + Multi-Draw Indirect + Instancing: **`LIVE_INTEGRATED` / `GPU_VERIFIED`** · Hierarchical Meshlet DAG / Mesh Shaders / Page Streaming: **`SCAFFOLD_ONLY` / `PARTIAL`**.

## 1. Verified code audit (`WS00` / `WS02`)

| Component | Real classification | Code evidence | Notes |
| :--- | :--- | :--- | :--- |
| GPU compute frustum cull + compaction + MDI | **`LIVE_INTEGRATED`** | [`gpu_driven_pass.rs`](../crates/engine_render/src/vulkan/gpu_driven_pass.rs) (`cs_cull_compact`), `render_frame.rs:1038–1569` | Active by default (`RenderPathMode::Auto`, ≥32 draws); portable compute + indirect path works on all Vulkan 1.3 GPUs without Mesh Shaders |
| GPU-to-GPU Hi-Z occlusion culling | **`LIVE_INTEGRATED` (conditional)** | `gpu_driven_pass.rs:113–117` (`hiz_visibility`), `live_passes.rs` | Runs when `resolve_enabled` (AA ≠ Native or render scale < 1.0) |
| Per-entity LOD selection with hysteresis | **`LIVE_INTEGRATED`** | `render_frame.rs:1612`, `textures.rs:812–830` | CPU LOD range selection + GPU threshold field in `GpuLodDraw` |
| CPU 512-triangle chunk culling | **`LIVE_INTEGRATED`** | `mesh_clusters.rs:14–41`, `render_frame.rs:1352` | Fixed 512-tri index chunks for meshes ≥8192 tris (not true meshlets / backface cones) |
| glTF node instancing preservation | **`LIVE_INTEGRATED` (M34)** | `engine_assets/src/lib.rs`, `production_slices.rs` | Cuts `Cozy Stone Village House.glb` GPU mesh storage from ~700 MB (14.3M dup tris) to 46.9 MB (405K unique tris) |
| Meshlet DAG (`MeshletAsset`, `evaluate_virtual_geometry_dag_cut`) | **`SCAFFOLD_ONLY`** | `crates/engine_render/src/meshlets.rs`, isolated `#[ignore]` test in `shader_vulkan_tests.rs:826` | Not invoked by `render_frame.rs` |
| Hardware Mesh Shaders (`VK_EXT_mesh_shader`) | **`NOT_IMPLEMENTED`** | Supported on RTX 3060 (256v/256p), not enabled at device creation | Compute + MDI path used intentionally for cross-GPU portability |
| Geometry page streaming / residency | **`NOT_IMPLEMENTED`** | — | Scene-level GPU mesh eviction (`evict_unreferenced_gpu_meshes`) implemented in M34 |

## 2. RTX 3060 Hardware capability & scaling (`WS04`)

- RTX 3060 supports `VK_EXT_mesh_shader`, `multiDrawIndirect`, `drawIndirectFirstInstance`.
- Real multi-asset triangle counts verified on GPU (see `MANDATO_34_PERFORMANCE_BENCHMARKS.md` and `geometry_scale.csv`):
  - `interior`: 2.05M unique / 2.38M rendered tris → **3.86 ms GPU (259 FPS)** at 1080p runtime Raster.
  - `village`: 0.41M unique (+0.85M CC0) / 15.1M instanced tris → **6.40 ms GPU (156 FPS)** at 1080p runtime Raster.
  - Progressive ladder (`100K` → `50M` instanced real-asset tris) executed via `--mandato34 scale` (results recorded in `docs/benchmarks/mandato34/scale_rtx3060/geometry_scale.csv`).
