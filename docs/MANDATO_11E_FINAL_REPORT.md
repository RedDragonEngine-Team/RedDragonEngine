# MANDATO 11E — REPORT FINALE: PERSISTENT GPU SCENE, INCREMENTAL RENDERING, DATA-ORIENTED ECS & SHADOW OPTIMIZATION

**Data**: 2026-12-09  
**Branch**: `modifiche-marco` (base `main` `f62a85a`)  
**Hardware di test**: Laptop 11th Gen Intel Core i5-1145G7 (4C/8T), 15.73 GB RAM, Intel(R) Iris(R) Xe Graphics (Driver `32.0.101.7088`, Vulkan 1.4.313 loader / Vulkan 1.3 device), Monitor 1920×1080 @ 60 Hz, Windows 11, `rustc 1.100.1`.  
**Nota UX**: Benchmark eseguiti con finestra nascosta (`with_visible(false)`, `1280×720` swapchain reale) senza disturbare il desktop dell'utente.

---

## 1. Audit delle Cause Reali dei 123 ms CPU in 11D (§2, §5)

Il profiling dettagliato di `crates/engine_render/src/vulkan/render_frame.rs` ha individuato **7 scansioni globali O(N) consecutive su `World.entities` a ogni singolo frame** anche su scene 100% statiche:
1. Scansione completa di tutte le entità per trovare 0–8 luci (`world.entities.values()`).
2. Seconda scansione completa di tutte le entità per estrarre `draw_list`, clonando `mesh_name` e `mat_name` (**200.000 allocazioni `String`/frame** a 100k entità) e chiamando `md.aabb()` per ogni entità (**10+ milioni di iterazioni sui vertici** per ricalcolare lo stesso AABB!).
3. `draw_list.sort_by(...)` con confronti stringa su 100.000 `DrawItem` ogni frame.
4. Terza scansione completa su 100k `DrawItem` per `ensure_mesh_uploaded`.
5. Quarta scansione completa su 100k `DrawItem` per ricostruire `gpu_batches` e `gpu_objects` + hashing dell'intero array.
6. Quinta scansione completa su 100k `Mat4` in `ShadowAtlasCache::hash_scene_casters`.
7. Loop shadow pass senza frustum culling per tile.

---

## 2. Architettura Prima vs Dopo (Mandato 11D → Mandato 11E)

| Sottosistema | Prima (Mandato 11D `f62a85a`) | Dopo (Mandato 11E su `modifiche-marco`) |
|---|---|---|
| **ECS Change Tracking (§4)** | Solo `revision_counter` interno; nessun journal delle entità modificate/rimosse. | **`RenderChangeJournal`** su `World` (`effective_scene_revision()`, `drain_render_journal()` con solo `&World` read-lock; collasso automatico in full rebuild oltre 16k modifiche bulk). |
| **Persistent Render Scene (§3, §5–§7)** | `draw_list` e `gpu_batches` distrutti e ricostruiti da zero a ogni frame. | Esteso **`RenderSceneCache`** con `cached_draw_items`, `entity_to_draw_slot`, `cached_mesh_bounds` (AABB calcolato **1 sola volta** per mesh unica), `cached_batches`, `cached_gpu_objects`, `cached_indirect_templates`, `entity_to_gpu_slot`, `batches_dirty`, `gpu_scene_version`. **Frame statico = O(1) (`0.0006 ms`)!** |
| **Aggiornamento Incrementale & Partial SSBO (§8, §10)** | Upload completo dell'intero SSBO (14,4 MB a 100k) ad ogni modifica. | Percorso **O(dirty)**: aggiorna in-place solo le entità nel journal e trasmette `pending_dirty_slots` a tutti i 3 slot FIF → **100% partial SSBO updates** (`102/102` su 1% e 10% dirty, `0` byte di object SSBO sui frame statici!). |
| **Persistent Light Scene & Shadow Optimization (§13–§14)** | Scansione completa del mondo per le luci + hash di 100k matrici + shadow pass senza frustum culling. | **`PersistentLightScene`** in `RenderSceneCache` (0 scansioni su frame statici), **`shadow_caster_version` O(1)** (`0.0012 ms`!) + **frustum culling per-tile** nel Shadow Atlas pass. |
| **Gestione Memoria VRAM (§20)** | Capacità SSBO cresceva fino a `131.072` senza mai ridursi. | **Shrink policy con hysteresis** (`maybe_shrink_capacity`, 60 frame sotto-utilizzati): verificata live (`buffer_shrinks: 1`, `instance_capacity` sceso automaticamente da `131.072` a `16.384` dopo la scena 100k!). |

---

## 3. Benchmark Comparativi Live Vulkan 1.3 (11D vs 11E, Intel Iris Xe `1280×720`)

Fonte dati grezzi: `docs/benchmarks/mandato11e_after/vulkan_11e_persistent_scene.json`.

| Scenario (`1280×720`, Iris Xe) | Entità | Dirty % | FPS 11D | **FPS 11E** | Speedup | Frame Avg (ms) | P99 (ms) | GPU TS (ms) | Extract (ms) | Shadow (ms) | Draws | Delta Parity |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `minimal_vsync_fifo_2fif` | 16 | 0% | 60.39 | **59.95** | 1.00× | 16.66 | 17.64 | 1.28 | 0.0006 | 0.0017 | 9 | **0** |
| `minimal_unlimited_2fif` | 16 | 0% | 606.23 | **541.84** | 0.89× | 1.84 | **2.21** | 1.26 | 0.0004 | 0.0009 | 9 | **0** |
| `minimal_custom_cap_120fps_2fif` | 16 | 0% | 119.79 | **119.81** | 1.00× | 8.33 | 8.34 | 1.27 | 0.0010 | 0.0010 | 9 | **0** |
| `scene_1000_traditional_cpu_cull_2fif` | 1,000 | 0% | 108.27 | **135.71** | **1.25×** | 7.35 | 10.12 | 6.49 | 0.0005 | 0.0013 | 697 | — |
| `scene_1000_gpu_driven_indirect_2fif` | 1,000 | 0% | 110.00 | **135.24** | **1.23×** | 7.37 | 10.34 | 6.71 | 0.0006 | 0.0017 | **9** | **0** |
| `scene_1000_gpu_driven_1fif` | 1,000 | 0% | 113.20 | **130.11** | **1.15×** | 7.66 | 10.93 | 6.99 | 0.0006 | 0.0015 | **9** | **0** |
| `scene_1000_gpu_driven_3fif` | 1,000 | 0% | 93.04 | **143.65** | **1.54×** | **6.94** | **10.12** | 6.90 | 0.0006 | 0.0014 | **9** | **0** |
| `scale_5000_static_gpu_driven_2fif` | 5,000 | 0% | 52.45 | **101.32** | **1.93×** | 9.84 | 13.90 | 8.87 | 0.0007 | 0.0019 | **9** | **0** |
| `scale_10000_static_gpu_driven_2fif` | 10,000 | 0% | 31.02 | **87.70** | **2.83×** | 11.38 | 14.98 | 10.24 | 0.0006 | 0.0013 | **9** | **0** |
| `dynamic_10000_1pct_dirty_gpu_driven` | 10,000 | **1%** | — | **81.21** | *(new)* | 12.15 | 15.97 | 10.60 | **0.1386** | 0.5605 | **9** | **0** |
| `dynamic_10000_10pct_dirty_gpu_driven` | 10,000 | **10%** | — | **77.09** | *(new)* | 12.11 | 22.98 | 11.03 | **0.9293** | 0.5574 | **9** | **0** |
| `scale_25000_static_gpu_driven_2fif` | 25,000 | 0% | 25.31 | **67.70** | **2.67×** | 14.74 | 22.84 | 12.71 | 0.0007 | 0.0015 | **9** | **0** |
| `scale_50000_static_gpu_driven_2fif` | 50,000 | 0% | 11.71 | **51.27** | **4.38×** | 19.48 | 31.35 | 15.47 | 0.0007 | 0.0016 | **9** | **0** |
| `scale_100000_static_gpu_driven_2fif` | 100,000 | 0% | 4.92 | **31.11** | **6.32×** | **32.12** | 54.18 | 26.82 | **0.0006** | **0.0012** | **9** | **0** |
| `synthetic_urban_2500_traditional` | 2,500 | 0% | 106.62 | 119.61 | 1.12× | 8.34 | 27.24 | 6.07 | 0.0007 | 0.0015 | 696 | — |
| `synthetic_urban_2500_gpu_driven` | 2,500 | 0% | 88.38 | **139.54** | **1.58×** | **7.14** | **10.35** | 6.36 | **0.0005** | **0.0016** | **9** | **0** |

### Highlights Chiave
1. **100.000 entità su Intel Iris Xe integrata**: da `4.92 FPS` (`203.20 ms`) a **`31.11 FPS` (`32.12 ms`) → 6.32× più veloce**, con estrazione CPU a **`0.0006 ms`** (600 ns!), preparazione ombre a **`0.0012 ms`**, `9` draw call e parità culling esatta (`delta = 0`).
2. **Scena urbana eterogenea (`synthetic_urban_2500`)**: il GPU-Driven **supera nettamente il renderer tradizionale** (**`139.54 FPS` vs `119.61 FPS` (+16.7%)**, **`P99 = 10.35 ms` vs `27.24 ms` (-62.0%)**, **`1% Low = 96.63 FPS` vs `36.71 FPS` (+163.2%)**, `9` vs `696` draw call!).
3. **Regressione 10k di 11D completamente eliminata**: da `31.02 FPS` a **`87.70 FPS` (+182.7%)**; e il renderer tradizionale 1k risale a **`135.71 FPS`** (superando i `122.20 FPS` di 11C grazie al Persistent RenderScene!).
4. **Scalabilità proporzionale alle modifiche reali (§24–§25)**: su 10.000 entità, `0%` dirty = `0.0006 ms` extract (`87.70 FPS`), `1%` dirty (100 entità) = `0.1386 ms` extract (`81.21 FPS`, **partial SSBO upload**), `10%` dirty (1.000 entità) = `0.9293 ms` extract (`77.09 FPS`, **partial SSBO upload**). Totale: **`102/102` partial SSBO updates**, **`1.016` static skips**, **`1.230` static cache hits**, **`buffer_shrinks = 1`** (`131.072 → 16.384` VRAM reclaimed).
5. **StagingRing stress test (>16 MiB chunked)**: `649.10 MiB/s` (`16.49 MiB` in `25.41 ms`, `1` backpressure wait).

---

## 4. Limitazioni & Blocchi Ambientali Dichiarati (§23, §28, §30)

1. **Vulkan Validation Layers (`RDE_VK_VALIDATION=1`)**: `validation_layers_active: false` — LunarG Vulkan SDK / `VK_LAYER_KHRONOS_validation` non installato su questo portatile; la validazione con layer Khronos resta **NON VERIFICATA** localmente (comando pronto per workstation: `$env:RDE_VK_VALIDATION="1"; .\target\release\engine-cli.exe bench-vulkan`).
2. **`Metallari vs Truzzi` (§28)**: progetto non presente su questo laptop; `synthetic_urban_2500_*` è esplicitamente una scena sintetica rappresentativa.
3. **Multi-Character GPU Skinning live in `SCENE_WGSL` (§16)**: `MultiCharacterBonePalette` (250 scheletri) è implementato e testato in `engine_render`; il binding SSBO live nel vertex shader per crowd multi-scheletro resta il passo successivo.
4. **GPU Culling Gerarchico per Chunk / HLOD & `vkCmdDrawIndexedIndirectCount` (§11–§12, §18)**: attualmente il compute shader `cs_cull_compact` valuta 100.000 istanze in ~1.8 ms CPU+GPU; l'aggiunta di coarse chunk culling e `vkCmdDrawIndexedIndirectCount` permetterà di scalare oltre 250k–1M istanze.
