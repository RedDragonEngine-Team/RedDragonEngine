# Mandato 34 — GPU Resource Lifetime Management Report (WS25)

- **Hardware**: NVIDIA GeForce RTX 3060 12 GB (`11.08 GiB` `DEVICE_LOCAL` budget)
- **Validation**: `VK_LAYER_KHRONOS_validation` + `VK_LAYER_VALIDATE_SYNC=1` (`0 errors / 0 warnings`)
- **Status**: `GPU_VERIFIED`

## 1. Analisi dei Bug del Mandato 33 e Nuovi Leak Individuati

### 1.1 Bug Storici Mandato 33
1. **`VK_ERROR_DEVICE_LOST` durante i cambi scena**: causato in M33 dalla distruzione prematura di buffer/immagini/BLAS ancora referenziati da command buffer in-flight.
2. **`VK_ERROR_OUT_OF_POOL_MEMORY` nel pool PBR**: mitigato in M33 tramite pool allocation dedicata / reset sicuro.

### 1.2 Tre Leak Reali di VRAM Scoperti e Risolti nel Mandato 34
Durante l'audit del Mandato 34 con `VK_EXT_memory_budget` reale su RTX 3060 12 GB, il cambio scena tra asset ad alta densità (`village` ↔ `characters`) ha evidenziato tre leak concreti non rilevati dai soli contatori interni dell'engine:
1. **`VulkanRenderer::mesh_cache` non evictava le mesh delle scene precedenti** → risolto con `evict_unreferenced_gpu_meshes(&[String])` in `crates/engine_render/src/vulkan_renderer.rs`.
2. **`PersistentRtxEngine` tratteneva i buffer BLAS/TLAS/triangoli e le `texture_images` della scena precedente** (~6.68 GB su `village` per triangoli flattenati + texture RTX) → risolto con `release_scene_accel()` in `crates/engine_render/src/vulkan/rtx_production.rs` che attende il completamento GPU, distrugge in ordine sicuro TLAS → BLAS → geometry/scratch/material/texture buffers e resetta `cached_scene_key` + `descriptors_dirty`.
3. **`textures.rs::clear_managed_textures()` non svuotava `self.extra_pbr_textures`** → causava un leak di ~1.2 GiB ad ogni cambio scena → risolto svuotando e distruggendo correttamente anche `extra_pbr_textures` dopo fence/idle GPU.

### 1.3 API Unificata `release_scene_gpu_resources`
Introdotta in `crates/engine_render/src/vulkan_renderer.rs`:
- Sincronizza i frame in-flight tramite `device_wait_idle()` (sicuro su cambio scena / unload).
- Invoca `clear_managed_textures()`, `evict_unreferenced_gpu_meshes()` e `rtx.release_scene_accel()`.
- Restituisce `SceneReleaseReport { meshes_evicted, mesh_bytes, accel_bytes }`.

## 2. Evidenza Misurata su RTX 3060 (`vvl_zero_warn/validate_run.json`)

| Ciclo | Scena Caricata | Mesh Evictate | Mesh Liberate | Accel RTX Liberate | VRAM `DEVICE_LOCAL` Post-Load | Errori VVL |
|---|---|---:|---:|---:|---:|---:|
| 0 | `characters` | 0 | 0 B | 0 B | 3426.6 MiB | 0 |
| 0 | `village` | 70 | 9.19 MB | 2.17 GB | 7745.2 MiB | 0 |
| 1 | `characters` | 62 | 46.92 MB | 6.68 GB | 3682.7 MiB | 0 |
| 1 | `village` | 70 | 9.19 MB | 2.17 GB | 7873.2 MiB | 0 |

Nessun `VK_ERROR_DEVICE_LOST`, nessun `VK_ERROR_OUT_OF_POOL_MEMORY`, 0 errori e 0 warning di validazione sincrona.

## 3. Limiti Residui Onesti
- Per i cambi scena completi l'engine utilizza `device_wait_idle()` prima del rilascio delle risorse (corretto e privo di race condition, ma non ancora non-bloccante con timeline semaphore per-risorsa).
- La deferred destruction queue con timeline semaphore / submission serials per streaming asincrono frame-by-frame (senza stall di cambio scena) rimane un miglioramento pianificato per il prossimo ciclo.
