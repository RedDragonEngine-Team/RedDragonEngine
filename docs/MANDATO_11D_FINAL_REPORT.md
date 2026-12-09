# MANDATO 11D — REPORT FINALE: GPU-DRIVEN BATCHING, MULTI-DRAW INDIRECT, VULKAN CORRECTNESS & SCALABILITY

**Data**: 2026-12-09  
**Repository**: `RedDragonEngine` (branch `main`, baseline 11C `0f70c08`)  
**Hardware di test**: Laptop 11th Gen Intel Core i5-1145G7 (4C/8T), 15.73 GB RAM, Intel(R) Iris(R) Xe Graphics (Driver `32.0.101.7088`, Vulkan 1.4.313 loader / Vulkan 1.3 device), Monitor 1920×1080 @ 60 Hz, Windows 11, `rustc 1.100.1`.

---

## 1. Architettura Prima vs Dopo (Mandato 11C → Mandato 11D)

| Area | Prima (Mandato 11C `0f70c08`) | Dopo (Mandato 11D) |
|---|---|---|
| **P0 Sincronizzazione Multi-Frame (§2)** | Un singolo `cull_ubo`, `instance_ssbo`, `indirect_cmd_ssbo`, `visible_indices_ssbo` e `desc_set` condivisi tra tutti i frame in flight → race condition a 3 FIF (`GpuVis = 1392` vs `696`). | **Risorse mutate allocate per `FrameContext` slot (`MAX_FRAMES_IN_FLIGHT = 3`)**: ogni slot possiede propri `cull_ubo`, `object_ssbo`, `indirect_cmd_ssbo`, `visible_indices_ssbo`, `compute_desc_set` e `graphics_desc_set`. Readback eseguito sullo **stesso slot completato** dopo `wait_for_fences` → **0 race condition** a 1, 2 e 3 FIF (`culling_parity_delta = 0` ovunque!). |
| **Push Constants per Entità (§4)** | `vkCmdPushConstants` + `vkCmdDrawIndexedIndirect(count=1)` emessi per ogni singola entità (`100.001` draw call su 100k entità). | **Eliminate dal percorso GPU-driven**: introdotto `GpuObjectData` (144 byte, `#[repr(C)]`, `Pod+Zeroable`) su **Descriptor Set 1** (`@group(1) @binding(0) gpu_objects`, `@group(1) @binding(1) visible_indices`) letto da `SCENE_WGSL` tramite `@builtin(instance_index)`. **1 solo `vkCmdPushConstants` sentinella per frame** (`emissive_flags.w = -1.0`). |
| **Batching Universale & Vero Instancing (§6–§8)** | Nessun raggruppamento; 1 indirect command per entità (`instance_count <= 1`). | Raggruppamento zero-alloc (`(&str, &str, usize, bool)`) per `(material, mesh, lod, is_transparent)` ordinato opachi-prima/trasparenti-dopo e per `(descriptor_set, vertex_buffer)`. Compute shader `cs_cull_compact` esegue `atomicAdd(&indirect_cmds[batch_id].instance_count, 1u)` e compatta `visible_indices[first_instance + local_slot] = idx`. Batch consecutivi compatibili uniti in **Multi-Draw Indirect (`vkCmdDrawIndexedIndirect(count = run_len)`)**. |
| **Feature Vulkan Abilitate (§3, §8)** | `multi_draw_indirect` e `draw_indirect_first_instance` non richiesti su `vk::DeviceCreateInfo`. | Abilitati esplicitamente su `vk::DeviceCreateInfo` quando supportati dall'hardware (`multi_draw_indirect = true`, `draw_indirect_first_instance = true` su Iris Xe). Set 1 sempre legato per conformità descriptor anche nei pass fallback/VFX. |
| **Renderer Adattivo (§10)** | Solo toggle booleano `gpu_driven_indirect_enabled`. | Introdotto `RenderPathMode` (`Auto`, `TraditionalCpu`, `GpuDrivenInstanced`) con fallback affidabile. |
| **Multi-Character GPU Skinning (§12)** | Singolo UBO globale da 64 ossa per 1 solo personaggio. | Aggiunto `MultiCharacterBonePalette` generico (indicizzato per `skin_offset` in `GpuObjectData`), verificato fino a **250 scheletri indipendenti** (12.000 matrici, 768 KB contigui). |
| **Vulkan Validation Hook (§3)** | Nessun hook runtime per attivare i layer. | Aggiunto `RDE_VK_VALIDATION=1` in `VulkanRenderer` con tracciamento `validation_layers_active` e diagnostica chiara se il LunarG SDK manca. |

---

## 2. Mappa delle Risorse per Frame & Layout GPU Buffer (§2, §4)

### Risorse per `FrameContext` Slot (`slot = current_frame % active_frames_in_flight`, `0..3`)
- **Condivise immutabili**: `compute_pipeline`, `pipeline_layout`, `compute_desc_layout`, `graphics_desc_layout`, mesh vertex/index buffers, texture materiali.
- **Per-slot mutabili** (`FrameGpuDrivenSlot`):
  1. `cull_ubo` (`GpuCullUniforms`, 128 B): frustum planes + `instance_count`.
  2. `object_ssbo` (`GpuObjectData[]`, **144 B/istanza**, crescita dinamica power-of-two `16k → 32k → 64k → 128k` + skip upload statico per slot tramite `last_uploaded_object_hash`).
  3. `indirect_cmd_ssbo` (`DrawIndexedIndirectCmd[]`, 20 B/batch, `STORAGE | INDIRECT | TRANSFER_DST`).
  4. `visible_indices_ssbo` (`u32[]`, 4 B/istanza, scritto da `cs_cull_compact` a `first_instance + local_slot`).
  5. `compute_desc_set` (Set 0 compute) + `graphics_desc_set` (Set 1 graphics, legato 1 volta per frame).

### Layout `GpuObjectData` (144 byte, allineamento 16B, identico CPU/WGSL)
| Offset | Campo | Tipo | Dimensione |
|---:|---|---|---:|
| `0` | `model` | `mat4x4<f32>` | 64 B |
| `64` | `base_color` | `vec4<f32>` | 16 B |
| `80` | `pbr_params` | `vec4<f32>` | 16 B |
| `96` | `emissive_flags` | `vec4<f32>` | 16 B |
| `112` | `bound_sphere` | `vec4<f32>` | 16 B |
| `128` | `batch_id, material_id, skin_offset, flags` | `4 × u32` | 16 B |

---

## 3. Benchmark Comparativi Live Vulkan 1.3 (11C vs 11D, Intel Iris Xe `1280×720`)

Fonte dati grezzi: `docs/benchmarks/mandato11d_after/vulkan_11d_batched_mdi.json`.

| Scenario (`1280×720`) | Entità | Draw Call 11C | **Draw Call 11D** | Batch 11D | FPS 11C | **FPS 11D** | P99 11D (ms) | GPU TS 11D (ms) | GPU Vis / CPU Vis | Delta Parity |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `minimal_vsync_fifo_2fif` | 16 | 17 | **9** | 16 | 60.26 | **60.39** | 19.62 | 1.37 | 17 / 17 | **0** |
| `minimal_unlimited_2fif` | 16 | 17 | **9** | 16 | 648.71 | **606.23** | 2.51 | 0.96 | 17 / 17 | **0** |
| `minimal_custom_cap_120fps_2fif` | 16 | 17 | **9** | 16 | 119.77 | **119.79** | 8.34 | 1.46 | 17 / 17 | **0** |
| `scene_1000_traditional_cpu_cull_2fif` | 1,000 | 697 | 697 | — | 122.20 | 108.27 | 10.99 | 8.07 | — | — |
| `scene_1000_gpu_driven_indirect_2fif` | 1,000 | 1,001 | **9** | 16 | 81.72 | **110.00 (+34.6%)** | 11.83 | 7.82 | 696 / 696 | **0** |
| `scene_1000_gpu_driven_1fif` | 1,000 | 74.31 FPS (1,001) | **9** | 16 | 74.31 | **113.20 (+52.3%)** | **10.49** | **7.62** | 696 / 696 | **0** |
| `scene_1000_gpu_driven_3fif` | 1,000 | 1,001 *(race 1392)* | **9** | 16 | *(race)* | **93.04 (race-free)** | 16.47 | 10.28 | **696 / 696** | **0** |
| `scale_5000_gpu_driven_2fif` | 5,000 | 5,001 | **9 (-99.8%)** | 16 | 39.82 | **52.45 (+31.7%)** | 24.98 | 15.14 | 2,169 / 2,169 | **0** |
| `scale_10000_gpu_driven_2fif` | 10,000 | 10,001 | **9 (-99.9%)** | 16 | 45.88 | 31.02 | 41.03 | 26.13 | 3,744 / 3,744 | **0** |
| `scale_25000_gpu_driven_2fif` | 25,000 | 25,001 | **9 (-99.96%)** | 16 | 19.68 | **25.31 (+28.6%)** | 47.44 | 18.80 | 8,186 / 8,186 | **0** |
| `scale_50000_gpu_driven_2fif` | 50,000 | 50,001 | **9 (-99.98%)** | 16 | 10.14 | **11.71 (+15.5%)** | 88.43 | 39.32 | 14,920 / 14,920 | **0** |
| `scale_100000_gpu_driven_2fif` | 100,000 | 100,001 | **9 (-99.991%)** | 16 | 4.29 | **4.92 (+14.7%)** | 210.42 | 79.66 | **27,799 / 27,799** | **0** |
| `synthetic_urban_2500_traditional` | 2,500 | 666 | 666 | — | 103.86 | 106.62 | 10.83 | 7.70 | — | — |
| `synthetic_urban_2500_gpu_driven` | 2,500 | 2,501 | **9 (-99.6%)** | 16 | 63.63 | **88.38 (+38.9%)** | **12.31** | 9.09 | **669 / 669** | **0** |

### Analisi dei Risultati & Parità Culling (§9, §10, §15)
1. **Riduzione strutturale delle chiamate CPU Vulkan**: da **100.001** a **9 chiamate `vkCmdDrawIndexedIndirect`** su 100.000 entità (**11.111× in meno**), e `state_binds` da **13.644** a **9** (**1.516× in meno**).
2. **Parità Culling GPU vs CPU esatta (`culling_parity_delta = 0`) su TUTTI gli scenari**: le discrepanze del Mandato 11C (`27.799 vs 27.798`, `669 vs 666`, `1392 vs 696` a 3 FIF) sono state completamente risolte: erano causate dal readback fuori fase di 1 frame e dalla race condition sul buffer `indirect_cmd_ssbo` condiviso.
3. **Skip upload statico**: `ssbo_uploads_skipped_static = 303` sui frame statici; **StagingRing stress test**: `16.49 MiB` (incl. mesh >16 MiB) in `23.87 ms` = **`690.98 MiB/s`**, `1` oversized chunked submit.
4. **Analisi onesta dei colli di bottiglia residui (§15)**:
   - Su **1.000 entità**, il nuovo GPU-Driven Batched MDI supera il renderer tradizionale (`113.20 FPS` 1-FIF / `110.00 FPS` 2-FIF vs `108.27 FPS` tradizionale, `9` vs `697` draw call).
   - Su **`synthetic_urban_2500`** su GPU integrata **Intel Iris Xe**, il GPU-Driven è salito del **+38.9%** (`63.63 → 88.38 FPS`, `9` draw call), ma il tradizionale (`106.62 FPS`, `GPU = 7.70 ms` vs `9.09 ms`) rimane più veloce di ~1.39 ms GPU su Iris Xe a causa del costo fisso della fetch SSBO per-vertice + pass compute su un'iGPU a banda condivisa con sole 2.5k istanze. Per questo `RenderPathMode::Auto` / selezione esplicita permette di usare sempre il percorso ottimale.
   - Su **100.000 entità**, `draw_calls` è ora **`9`**, ma la CPU spende ancora ~123 ms nell'estrazione per-frame del `BTreeMap<EntityId, Entity>` (`draw_list`) e nel loop CPU del `ShadowAtlas` prima del pass GPU-driven. Eliminare l'estrazione per-frame di `World.entities` tramite un **GPU Scene Buffer persistente aggiornato solo su eventi dirty/spawn/despawn** è il prossimo passo architetturale ad alto impatto.

---

## 4. Vulkan Validation Layers (§3)

- Comando riproducibile su workstation dotata di LunarG Vulkan SDK:
  ```powershell
  $env:RDE_VK_VALIDATION = "1"
  .\target\release\engine-cli.exe bench-vulkan --out docs\benchmarks\mandato11d_after\vulkan_validation_run.json
  ```
- **Stato su questo portatile**: `validation_layers_active: false` (`VK_LAYER_KHRONOS_validation` non installato — confermato da `vulkaninfo --summary`). La validazione con layer Khronos resta quindi **esplicitamente NON VERIFICATA** su questa macchina.

---

## 5. Limitazioni & Problemi Aperti (§18–§19)

1. **Estrazione CPU per-frame di `World.entities` (`render_frame.rs`)**: per scalare 100k+ entità a 60+ FPS occorre mantenere `gpu_objects` persistente e aggiornarlo incrementalmente su dirty-flag senza scansionare l'intero `BTreeMap` ogni frame.
2. **`vkCmdDrawIndexedIndirectCount`**: l'attuale path usa `vkCmdDrawIndexedIndirect` con multi-draw per batch run (9 chiamate CPU); `vkCmdDrawIndexedIndirectCount` (Vulkan 1.2 core) permetterà di saltare anche i batch completamente cullati (`instance_count == 0`).
3. **Vulkan Validation Layers**: da eseguire su workstation con LunarG Vulkan SDK usando `RDE_VK_VALIDATION=1`.
4. **Multi-character GPU Skinning binding live**: `MultiCharacterBonePalette` è pronto e testato fino a 250 scheletri, ma il binding SSBO live in `SCENE_WGSL` per crowd multi-scheletro sostituirà il fallback CPU di `zombie_enemy.rs` nella prossima iterazione.
