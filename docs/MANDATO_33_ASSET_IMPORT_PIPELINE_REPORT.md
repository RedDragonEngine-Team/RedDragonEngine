# MANDATO 33 — Asset Import & Cooking Pipeline Report (`WS03`, `WS06`)

**Core Module**: [import_manager.rs](file:///d:/Storage/Project/Engine/crates/engine_assets/src/import_manager.rs)  
**CLI Commands**: [main.rs](file:///d:/Storage/Project/Engine/crates/engine_cli/src/main.rs) (`scan-assets`, `import-assets`)  
**Measured Artifacts**: [import_cold_cache.json](file:///d:/Storage/Project/Engine/docs/benchmarks/mandato33/import_cold_cache.json), [import_warm_incremental.json](file:///d:/Storage/Project/Engine/docs/benchmarks/mandato33/import_warm_incremental.json)

## 1. Architecture Implemented (`WS03` + `WS06`)

- **Recursive & Archive-Aware Discovery**: Handles spaces, Unicode paths, nested subdirectories, `.glb`, `.gltf`, and `.zip` archives (read-only extraction to `Saved/DDC/user_zip_extract/`).
- **Bounded Parallel Worker Pool**: `AssetImportManager` executes prioritized `ImportJob` queues across configurable worker threads (`--workers N`) with `AtomicBool` cooperative cancellation, RAM/CPU bounds, and per-asset structured logs.
- **Content-Addressed Incremental DDC**: Streaming 1 MiB chunk BLAKE3 hashing persists cooked metadata under `Saved/DDC/import_manager_cache.json`. Unchanged source files are skipped without re-parsing or re-cooking.
- **Runtime Mesh Cooking (`cook_mesh_for_runtime`)**:
  - `meshopt::optimize_vertex_cache` (ACMR vertex-cache optimization)
  - MikkTSpace tangent generation when missing
  - Tight AABB + bounding sphere computation
  - LOD triangle target & meshlet cluster budgeting

## 2. Measured Cold vs Warm Incremental Performance (11 User Assets, ~1.0 GB)

| Run Type | Command | Workers | Total Jobs | Completed | Skipped (DDC Hit) | Failed | Wall-Clock Time |
| :--- | :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| **Cold Import (`--force`)** | `engine-cli import-assets --dir "..." --workers 4 --force` | 4 | 11 | 11 | 0 | 0 | **368.38 ms** |
| **Warm Incremental** | `engine-cli import-assets --dir "..." --workers 4` | 4 | 11 | 11 | **11 (100%)** | 0 | **76.58 ms** |
| **Full Deep Scan** | `engine-cli scan-assets --dir "..."` | 1 | 11 | 11 | — | 0 | **9,376.07 ms** |

**Speedup (Warm Incremental vs Cold)**: **4.81× faster** with zero unnecessary recompilation.

## 3. Unit Tests Verified

- `import_manager::tests::gltf_extension_classification_never_overstates_deserialized_only` — **PASS**
- `import_manager::tests::incremental_import_manager_skips_unchanged_assets` — **PASS**
