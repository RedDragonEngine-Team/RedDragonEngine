# Mandato 34 — RTX Performance Engineering Report (WS11)

- **Hardware**: NVIDIA GeForce RTX 3060 12 GB (`0x2504`, driver `610.88`, Vulkan `1.4.341`, 28 RT Cores Gen2)
- **Artifacts**: `docs/benchmarks/mandato34/baseline_rtx3060/benchmark_matrix.csv` vs `docs/benchmarks/mandato34/post_opt_rtx3060/benchmark_matrix.csv`
- **Status**: `GPU_VERIFIED`

## 1. Ottimizzazioni RTX Implementate nel Mandato 34

1. **O(1) Scene Signature Short-Circuit (`crates/engine_render/src/vulkan/rtx_production.rs`)**:
   - Introdotto `cached_scene_key: Option<(u64, u64, usize, u64, u64)>` (`world_id, effective_scene_revision, entity_count, material_revision, mesh_version`) per evitare il ricalcolo O(N) per-frame di `compute_scene_signature(ctx)` su scene statiche/camera-only.
   - Integrato dal fix WS42 su `crates/engine_core/src/command.rs` (`w.invalidate_caches()` in `SetTransform`, `AssignMesh`, `AssignMaterial` e relativi `UndoDelta`) per garantire zero stale-BLAS/TLAS durante l'editing live.
2. **Steady-State Descriptor Write Reduction (`descriptors_dirty`)**:
   - Separati gli aggiornamenti persistenti (TLAS, geometry/material/light SSBO, bindless 128-image array, HDRI env) dai 6 ping-pong buffer per-frame.
   - Riduce le `vkUpdateDescriptorSets` a regime da **24 write** (incluso l'array bindless da 128 immagini) a **6 write** per frame.
3. **VRAM Release & Accel Lifecycle (`release_scene_accel`)**:
   - Rilascio completo di TLAS, BLAS, triangle/material buffers, scratch buffers e `texture_images` RTX al cambio scena, azzerando i leak multi-GB tra scene reali (`village` → `characters`: `6.68 GB` accel rilasciati).
4. **Live RTX HDRI Environment & Half-Res GI Control**:
   - Unificata la sorgente HDRI OpenEXR/HDR tra Raster e Hardware RTX + toggle live `rtx_half_res_gi` dall'Editor Graphics Studio.

## 2. Confronto Prima / Dopo su RTX 3060 (`rtx_balanced`)

| Scena | Risoluzione | Baseline Avg / P99 (ms) | Post-Opt Avg / P99 (ms) | Delta Avg | Delta P99 | Baseline → Post-Opt 1% Low FPS | VRAM Baseline → Post-Opt (MiB) | Note |
|---|---|---:|---:|---:|---:|---:|---:|---|
| `village` (15.1M tris) | 720p | 10.82 / 12.09 | **10.57 / 10.85** | −2.4% | **−10.3%** | 82.7 → **92.2** (+11.5%) | 8566 → **7773** (−793) | Clean |
| `village` (15.1M tris) | 1080p | 23.77 / 24.69 | **23.09 / 23.38** | −2.9% | **−5.3%** | 40.5 → **42.8** (+5.7%) | 8566 → **7773** (−793) | Clean |
| `village` (15.1M tris) | 1440p | 41.49 / 43.51 | **40.32 / 40.55** | −2.8% | **−6.8%** | 23.0 → **24.7** (+7.4%) | 8566 → **7773** (−793) | Clean |
| `characters` (198K tris) | 1080p | 35.45 / 36.62 | **35.10 / 35.47** | −1.0% | **−3.1%** | 27.3 → **28.2** (+3.3%) | 5038 → **3918** (−1120) | Clean |
| `characters` (198K tris) | 1440p | 63.53 / 67.04 | **62.41 / 63.02** | −1.8% | **−6.0%** | 14.9 → **15.9** (+6.7%) | 5038 → **3918** (−1120) | Clean |
| `interior` (2.44M tris) | 1080p | 64.24 / 65.55 | **63.08 / 63.51** | −1.8% | **−3.1%** | 15.3 → **15.7** (+2.6%) | 2642 → **2640** | `CONTAMINATED` (post-opt) |

## 3. Analisi dei Colli di Bottiglia Residui su RTX 3060
- **Flattened Triangle Storage in `PersistentRtxEngine`**: oggi `PersistentRtxEngine` appiattisce ancora le istanze in un singolo buffer `ProdTriGpu` invece di usare TLAS multi-istanza con BLAS per-mesh condivisi. Su `Cozy Stone Village House.glb` (405K tris unici, 14.3M istanziati) questo costa ~5.2 GB di buffer triangoli + ~922 MiB BLAS. Passare a BLAS per-mesh + TLAS instancing è l'intervento #1 consigliato per il prossimo ciclo (riduzione stimata ~8× sulla VRAM RTX).
- **Ray Query Cost in Interni (`interior`, 17.16 rays/pixel)**: su `01_architectural_interior` il costo `gpu_rayquery_ms` è 67.06 ms a 1080p (vs 16–26 ms su esterni/personaggi) per elevata divergenza dei raggi secondari in ambiente chiuso.
- **BLAS Compaction (`VK_BUILD_ACCELERATION_STRUCTURE_ALLOW_COMPACTION_BIT_KHR`) e Checkerboard Tracing**: non ancora implementati in runtime (restano miglioramenti ad alto impatto per RTX 3060).
