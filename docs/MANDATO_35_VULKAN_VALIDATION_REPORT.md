# MANDATO 35 — Complete Vulkan Validation & Resource Lifetime Report (`WS43`, `WS44`)

## 1. Stato di Classificazione
- **Core Validation + Synchronization Validation (`WS43`)**: **`GPU_VERIFIED` / `PRODUCTION_VERIFIED` (`0` errori, `0` warning, `0` sync violations)**
- **Best Practices Validation — Riproduzione Esatta Configurazione M34 (`WS43`)**: **`GPU_VERIFIED` (`0` errori, `0` warning, `27` performance notice non soppressi)**
- **GPU-Assisted Validation (`VK_LAYER_GPUAV_ENABLE=1`) (`WS43`)**: **`GPU_VERIFIED` (`4/4` test GPU superati con `0` errori di validazione)**
- **Resource Lifetime & Scene Unload/Reload Determinism (`WS44`)**: **`GPU_VERIFIED` / `PRODUCTION_VERIFIED`**
- **Evidenze JSON & Log**:
  - [`docs/benchmarks/mandato35/Validation/validate_core_sync.json`](file:///c:/Users/Marco/RedDragonEngine/docs/benchmarks/mandato35/Validation/validate_core_sync.json)
  - [`docs/benchmarks/mandato35/Validation/validate_core_sync_best_practices.json`](file:///c:/Users/Marco/RedDragonEngine/docs/benchmarks/mandato35/Validation/validate_core_sync_best_practices.json)
  - [`docs/benchmarks/mandato35/Validation/vvl_core_sync_stderr.log`](file:///c:/Users/Marco/RedDragonEngine/docs/benchmarks/mandato35/Validation/vvl_core_sync_stderr.log)
  - [`docs/benchmarks/mandato35/Validation/vvl_best_practices_stderr.log`](file:///c:/Users/Marco/RedDragonEngine/docs/benchmarks/mandato35/Validation/vvl_best_practices_stderr.log)
  - [`docs/benchmarks/mandato35/Validation/vvl_gpu_av_stdout.log`](file:///c:/Users/Marco/RedDragonEngine/docs/benchmarks/mandato35/Validation/vvl_gpu_av_stdout.log)

---

## 2. Layer e Configurazioni Eseguite sulla Revisione Finale del Codice (`WS43`)

È stata utilizzata la layer ufficiale Khronos `VK_LAYER_KHRONOS_validation` (`v1.4.370`, caricata senza necessità di UAC tramite `VK_ADD_LAYER_PATH="$PWD\Saved\Tools\vvl"` e intercettata dal debug messenger atomico di `VulkanRenderer::validation_counts() -> Option<(u64, u64, u64)>`).

### 2.1 Bug Reale Intercettato e Risolto Durante la Validazione
Al primo passaggio sulla nuova funzione di readback radiometrico scene-linear (`readback_hdr_linear_image` in [`rtx_production.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/vulkan/rtx_production.rs)), `Core Validation` e `GPU-AV` hanno segnalato:
- **`VUID-vkCmdCopyBuffer-srcBuffer-00118`**: i buffer `prod_albedo_fp16` e `prod_den_fp16` erano stati creati con il solo flag `VK_BUFFER_USAGE_STORAGE_BUFFER_BIT` senza `VK_BUFFER_USAGE_TRANSFER_SRC_BIT`.
- **Correzione applicata**: aggiunto `vk::BufferUsageFlags::TRANSFER_SRC` alla creazione di entrambi i buffer in `ensure_targets()`, ricompilato il binario finale e rieseguite integralmente tutte e tre le configurazioni di validazione sottostanti.

---

## 3. Risultati delle Tre Configurazioni di Validazione (`WS43`)

| Configurazione | Variabili / Feature Layer Realmente Attive | Workload Eseguito | Errori | Warning | Performance Notice | Esito |
|---|---|---|---:|---:|---:|---|
| **Config 1 — Core + Sync** | `RDE_VK_VALIDATION=1`, `VK_LAYER_VALIDATE_SYNC=1` | 2 cicli completi × 3 scene reali (`characters`, `village` 14,3M tri / 161 tex, `industrial_product`), switch Raster↔RTX, load/rotazione HDRI `.exr`, resize, mutazioni `Tier 4`, `Tier 0`, `Tier 2`, `Tier 3` + readback FP16 HDR | **0** | **0** | **0** | **PASS (`[0, 0, 0]`)** |
| **Config 2 — Core + Sync + Best Practices** *(riproduzione esatta M34 Run #1)* | `RDE_VK_VALIDATION=1`, `VK_LAYER_VALIDATE_SYNC=1`, `VK_LAYER_VALIDATE_BEST_PRACTICES=1` | Identico workload multi-ciclo di Config 1 (confronto a parità di configurazione con i 23 perf notice di M34) | **0** | **0** | **27** *(non soppressi)* | **PASS (`[0, 0, 27]`)** |
| **Config 3 — GPU-Assisted Validation (GPU-AV)** | `VK_INSTANCE_LAYERS=VK_LAYER_KHRONOS_validation`, `VK_LAYER_GPUAV_ENABLE=1` | Suite GPU `rtx_production` (`svgf_reprojection_motion/depth/surface` + `shared_blas_multi_instance_compaction_and_incremental_tiers` `1 → 10.000` istanze) | **0** | *solo info layer init* | **0** | **PASS (`4/4` test ok)** |

### Analisi Trasparente dei 27 Performance Notice in Config 2 (`Best Practices`)
Conformemente al divieto di `WS43` (*"Non confrontare zero warning ottenuti con configurazioni differenti come se fossero equivalenti; non sopprimere artificialmente warning"*):
- Con `VK_LAYER_VALIDATE_BEST_PRACTICES=1` (la stessa configurazione che nel Mandato 34 produceva `23` performance warning), si registrano **`0` errori, `0` warning di correttezza/sincronizzazione e `27` avvisi `PERF`**, tutti appartenenti alla medesima classe `BestPractices-vkBindBufferMemory-small-dedicated-allocation` / `vkBindImageMemory` durante l'inizializzazione iniziale dei piccoli buffer/texture fallback (`16 B`..`351 KiB`, sotto la soglia di sub-allocazione Khronos di `1 MiB`). I `+4` notice rispetto ai `23` di M34 corrispondono ai nuovi piccoli buffer statici introdotti in M35 (es. buffer luci canoniche `RtxLightGpu` e query pool di compaction). Durante i cicli di rendering steady-state e gli switch scena non si genera una crescita illimitata di notice.

---

## 4. Verifica Resource Lifetime & Assenza di Leak al Cambio Scena (`WS44`)

Dal tracciato [`validate_core_sync.json`](file:///c:/Users/Marco/RedDragonEngine/docs/benchmarks/mandato35/Validation/validate_core_sync.json) su cicli ripetuti di caricamento, mutazione dinamica (`spawn` / `direct ECS transform edit` / `despawn` / `material edit` / `HDRI switch`) e scaricamento completo (`release_scene_gpu_resources`):

| Scena nel Ciclo | VRAM Ciclo 0 (`MiB`) | VRAM Ciclo 1 (`MiB`) | Delta Ciclo 0 → Ciclo 1 | Risorse Evicted al Cambio Scena | Tiers Incrementali Verificati senza Stale Cache |
|---|---:|---:|---:|---|---|
| `characters` | 3.420,08203125 | 3.422,14453125 | +2,06 MiB *(pool warm)* | `75` mesh (`9,39 MiB`), `2,03 GiB` AS/tex | `Tier4` → `Tier0` → `Tier2` → `3× Tier3` |
| **`village` (14,3M tri, 161 tex)** | **2.980,39453125** | **2.980,39453125** | **`0,00000000 MiB` (identico al byte!)** | `59` mesh (`14,18 MiB`), `1,84 GiB` AS/tex | `Tier4` → `2× Tier0` → `Tier4` → `2× Tier3` |
| **`industrial_product`** | **803,76953125** | **803,76953125** | **`0,00000000 MiB` (identico al byte!)** | `3` mesh (`4,68 MiB`), `40,82 MiB` AS/tex | `Tier4` → `Tier0` → `Tier2` → `3× Tier3` |

Nessun `VK_ERROR_DEVICE_LOST`, nessun `ERROR_OUT_OF_POOL_MEMORY`, nessun `use-after-free`, `double-free` o `NaN/Inf` rilevato.
