# MANDATO 45 — Virtualized Geometry & 14.27M-Triangle Real Asset Validation (WS06)

- **Real Asset Benchmark (`02_cozy_stone_house`, `D:\materiale-per-engine`):**
  - Instanced triangles: **14,270,408** (`483` entities).
  - M44 Final Raster: `18.560 ms` (`53.9 FPS`) -> **M45 Early-Z + Depth Prepass + GPU-Driven Indirect + Mesh Clusters: `10.019 ms` (`99.8 FPS`)**!
  - M45 RTX Hybrid: **`3.289 ms` (`304.0 FPS`)**.
- **Honest Classification:** GPU-driven indirect culling + Hi-Z occlusion culling + meshlet cluster culling (`mandato30_meshlet_cluster_cull_on_vulkan`, `mandato31_visbuffer_decode_on_vulkan`) are `PRODUCTION_READY` / `GPU_VERIFIED`; full Nanite-equivalent continuous DAG streaming is NOT claimed (`PARTIAL`).
