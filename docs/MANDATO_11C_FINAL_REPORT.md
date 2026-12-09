# MANDATO 11C — REPORT FINALE: ARCHITECTURAL CONSOLIDATION, SCALABILITY & PRODUCTION VALIDATION

**Data**: 2026-12-09  
**Repository**: `RedDragonEngine` (branch `main`, baseline `4df164f`)  
**Hardware di test**: Laptop 11th Gen Intel Core i5-1145G7 (4C/8T), 15.73 GB RAM, Intel(R) Iris(R) Xe Graphics (Driver `32.0.101.7088`, Vulkan 1.4.313 loader / Vulkan 1.3 device), Monitor 1920×1080 @ 60 Hz, Windows 11, `rustc 1.100.1`.

---

## 1. Sintesi Architetturale Prima vs Dopo (Mandato 11B → Mandato 11C)

| Area | Stato a fine Mandato 11B (`4df164f`) | Stato a fine Mandato 11C |
|---|---|---|
| **Isolamento Plugin nell'Editor (§11)** | `engine_editor` dipendeva obbligatoriamente da `plugin_prerendered_bg` e `plugin_survival_horror` (~51 riferimenti diretti in 14 file). | **`engine_editor` compila pulito con `--no-default-features`** e in tutte le 4 combinazioni (`none`, solo `prerendered_bg`, solo `survival_horror`, tutti). Estensioni registrate su `EditorExtensionRegistry`. |
| **Scalabilità GPU-Driven (§2)** | Capacità fissa a `16.384` istanze e `2.048` comandi indirect (troncamento oltre il limite). | **Ridimensionamento dinamico power-of-two** (`ensure_capacity` → `131.072` istanze / `131.072` indirect cmd nei test 100k, `buffer_resizes = 5`, **0 oggetti persi**). |
| **Render Graph Caching (§5)** | `RenderGraph::default_pbr_pipeline(w, h).compile()` ricompilato a ogni singolo frame. | **Caching per chiave topologica `(w, h, gpu_driven, prerendered)`**: solo **5 compilazioni totali su 836+ frame** (0 ricompilazioni a regime). Minimal Unlimited salito da `517.43` a **`648.71 FPS` (+25.4%)**. |
| **VulkanStagingRing Stress & Oversized (§8)** | Testato solo con 3 submit e `0` backpressure waits; payload > 8 MiB rifiutati con fallback sincrono. | **Chunked streaming automatico** in slice da 4 MiB con `dst_offset` + `flush_all()`. Stress test live: **25 mesh uniche + 1 mesh >16 MiB** (`16.49 MiB` in `25.28 ms` = **`652.39 MiB/s`**, `29` async submit, `1` chunked oversized submit, `4` backpressure waits, picco `8.11 MiB`). |
| **GPU Skinning senza duplicazione (§6)** | `engine_runtime` e `zombie_enemy.rs` eseguivano `upload_skin_matrices(..., true)` **e contemporaneamente** CPU skinning nello stesso frame. | **Doppio skinning eliminato**: `engine_runtime` usa GPU UBO skinning con fallback CPU solo in caso di errore; `zombie_enemy.rs` (multi-character fallback) disabilita esplicitamente il GPU UBO (`enabled = false`). |
| **ECS `WorldAccel` & `AssetRegistry` (§9, §13)** | Indici veloci, ma mancavano test dedicati di collisione hash e isolamento CoW; `prepare_indexes()` non collegato allo streaming urbano. | Verificati con test automatici: collisione hash FNV-1a sintetica, nomi duplicati, rename, tag, reparent, despawn, stale handle, isolamento Copy-On-Write su `AssetRegistry` + RAM reclaim. `prepare_indexes()` collegato al tile streaming urbano (`pie_loop.rs`). |
| **Unified `GameSession` Multi-FPS (§10, §14)** | `step_player_gameplay()` testato a 60 Hz fisso. | Aggiunto `step_player_gameplay_fixed()` con accumulatore fixed-timestep (`1/60s`) e test automatico di coerenza a **30, 60, 120, 144 e 200 FPS**. |
| **Guardrail Architetturali (§16)** | Test anti-hardcoding presenti. | Aggiunto test di regressione automatico (`test_mandato_11c_architectural_guardrails_no_legacy_meshes_and_optional_plugins`) che blocca la reintroduzione di `EngineContext::meshes` o dipendenze plugin obbligatorie. |

---

## 2. Build Plugin-Free Verificate (§11)

Tutte le seguenti compilazioni sono state eseguite e superate con codice di uscita `0`:
- `cargo check -p engine_editor --no-default-features` — **PASS**
- `cargo check -p engine_editor --no-default-features --features plugin_prerendered_bg` — **PASS**
- `cargo check -p engine_editor --no-default-features --features plugin_survival_horror` — **PASS**
- `cargo check -p engine_editor` (tutti i plugin) — **PASS**
- `cargo check -p engine_runtime --no-default-features` — **PASS**
- `cargo check -p engine_cli --no-default-features` — **PASS**

### Conteggio Riferimenti Legacy Residui
- `ctx.meshes.write()` / `ctx.meshes.read()` / `EngineContext::meshes`: **0** (protetto da guardrail automatico).
- Dipendenze plugin obbligatorie in `engine_editor`, `engine_runtime`, `engine_cli`: **0** (tutte opzionali via Cargo feature e protette da guardrail automatico).
- Riferimenti `#[cfg(feature = "plugin_*")]` dentro `engine_editor`: isolati nei 14 file opzionali, completamente esclusi dalla compilazione plugin-free.

---

## 3. Benchmark Live Vulkan 1.3 di Scalabilità, Culling & Streaming (§2–§5, §8, §14–§15)

Fonte dati grezzi: `docs/benchmarks/mandato11c_after/vulkan_11c_scalability.json` (`1280×720`, Intel Iris Xe, `multi_draw_indirect_supported = true`, `supported_present_modes = ["IMMEDIATE", "FIFO"]`).

| Scenario (`1280×720`, Iris Xe) | Entità | GPU-Driven | FPS Medi | Frame Avg (ms) | P99 (ms) | 1% Low (FPS) | GPU TS (ms) | Draw Calls | GPU Vis | CPU Vis | SSBO Cap |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `minimal_vsync_fifo_2fif` | 16 | Sì | **60.26** | 16.58 | 18.86 | 53.03 | 1.29 | 17 | 17 | 17 | 16,384 |
| `minimal_unlimited_2fif` | 16 | Sì | **648.71** | **1.53** | **2.73** | **366.41** | **0.90** | 17 | 17 | 17 | 16,384 |
| `minimal_custom_cap_120fps_2fif` | 16 | Sì | **119.77** | 8.33 | 8.35 | 119.79 | 1.20 | 17 | 17 | 17 | 16,384 |
| `scene_1000_traditional_cpu_cull_2fif` | 1,000 | No | 122.20 | 8.16 | 9.26 | 108.01 | 6.98 | 697 | — | — | 16,384 |
| `scene_1000_gpu_driven_indirect_2fif` | 1,000 | Sì | 81.72 | 12.22 | 17.66 | 56.64 | 10.66 | 1,001 | 696 | 696 | 16,384 |
| `scale_5000_gpu_driven_2fif` | 5,000 | Sì | 39.82 | 25.09 | 26.45 | 37.81 | 20.76 | 5,001 | 2,169 | 2,169 | 16,384 |
| `scale_10000_gpu_driven_2fif` | 10,000 | Sì | 45.88 | 21.78 | 27.23 | 36.73 | 13.56 | 10,001 | 3,744 | 3,744 | 16,384 |
| `scale_25000_gpu_driven_2fif` | 25,000 | Sì | 19.68 | 50.77 | 59.99 | 16.67 | 29.71 | 25,001 | 8,186 | 8,186 | **32,768** |
| `scale_50000_gpu_driven_2fif` | 50,000 | Sì | 10.14 | 98.60 | 101.47 | 9.85 | 41.31 | 50,001 | 14,920 | 14,920 | **65,536** |
| `scale_100000_gpu_driven_2fif` | 100,000 | Sì | 4.29 | 233.16 | 268.75 | 3.72 | 83.34 | 100,001 | 27,799 | 27,798 | **131,072** |
| `synthetic_urban_2500_traditional` *(sintetica)* | 2,500 | No | **103.86** | 9.61 | 13.51 | 74.00 | 7.25 | 666 | — | — | 131,072 |
| `synthetic_urban_2500_gpu_driven` *(sintetica)* | 2,500 | Sì | 63.63 | 15.70 | 18.05 | 55.42 | 12.54 | 2,501 | 669 | 666 | 131,072 |

### Stress Test `VulkanStagingRing` (§8)
- **Workload**: 24 mesh procedurali uniche (~500 KB ciascuna) + 1 mesh oversized >16 MiB (`420×420` subdivisions).
- **Risultati**: `16.49 MiB` trasferiti in **`25.28 ms`** (**`652.39 MiB/s`**), `29` async submits, **`1` oversized chunked submit**, `4` backpressure waits puliti, picco in-flight **`8.11 MiB`** (sempre entro il ring da 16 MiB, zero allocazioni extra di staging).

### Reproducibilità Benchmark CPU / ECS (§1)
Fonte: `docs/benchmarks/mandato11c_after/arch_11c.json`:
- `spawn_10k_ms`: **14.65 ms** (-57.4% vs `34.36 ms` P0 baseline)
- `find_by_name_1k_ms`: **8.24 ms** (-37.3% vs `13.15 ms` M11)
- `matrix_checksum`: **`86.97473907470703`** (bit-exact)
- `profiler_overhead`: **7.27 µs/frame** (25 scope)

---

## 4. Vulkan Validation Layers Audit (§7)

Verifica diretta sull'ambiente locale tramite `vulkaninfo --summary`:
- `Vulkan Instance Version: 1.4.313`, `deviceName = Intel(R) Iris(R) Xe Graphics`, `driverVersion = 101.7088`.
- **`Instance Layers:` vuoto** (`Registry lookup failed to get layer manifest files` — LunarG Vulkan SDK / `VK_LAYER_KHRONOS_validation` **non installato** su questo portatile).
- **Dichiarazione esplicita (§7)**: la validazione tramite Vulkan Validation Layers **NON** è stata eseguita su questa macchina per assenza del LunarG SDK e resta quindi **NON VERIFICATA** fino all'esecuzione su workstation dotata di SDK.

---

## 5. Problemi Aperti e Colli di Bottiglia Rilevati dai Benchmark (§3, §15, §18–§19)

L'esecuzione dei benchmark live fino a 100.000 istanze ha esposto con precisione chirurgica i prossimi interventi di ottimizzazione (non nascosti né mascherati):
1. **Per-instance Push Constants vs SSBO Multi-Draw Indirect (`§3`)**: attualmente `render_frame.rs` registra una coppia `vkCmdPushConstants` + `vkCmdDrawIndexedIndirect(count=1)` per ogni entità (100.001 chiamate CPU su 100k istanze; 2.501 vs 666 su `synthetic_urban_2500`). Questo spiega perché sulla scena urbana sintetica da 2.500 entità (con molte geometrie eterogenee) il CPU culling tradizionale (`666` draw call, `103.86 FPS`) supera l'attuale indirect 1-per-entità (`2.501` draw call, `63.63 FPS`). **Soluzione architetturale chiara per il passo successivo**: spostare `ObjectPush` (`model`, `base_color`, `pbr_params`) in un SSBO letto da `SCENE_WGSL` tramite `gl_InstanceIndex` + `visible_indices`, comprimendo 100.000 istanze in **1 singola chiamata `vkCmdDrawIndexedIndirectCount` per mesh unica** (~5–20 draw call CPU totali).
2. **Per-frame `indirect_cmd_ssbo` ring-buffering (3 FIF)**: nel benchmark `scene_1000_gpu_driven_3fif`, il buffer `indirect_cmd_ssbo` condiviso tra 3 frame in flight ha prodotto `GpuVis = 1392` (sovrapposizione `atomicAdd` tra frame consecutivi). Duplicare `indirect_cmd_ssbo` per ogni slot di `FrameContext` (1..=3) eliminerà completamente l'overlap a 3 FIF.
3. **`Metallari vs Truzzi` (§15)**: il progetto e i relativi asset non sono presenti su questo portatile. I risultati in `synthetic_urban_2500_*` sono esplicitamente marcati come **scena urbana sintetica rappresentativa** e non rappresentano benchmark di `Metallari vs Truzzi`. Il runner `engine-cli bench-vulkan` è pronto per essere eseguito sulla macchina che dispone del progetto.
4. **Virtual Geometry (`meshlets.rs`) e Virtual Texturing (`virtual_texture.rs`) (§17)**: mantenuti esplicitamente sperimentali (`L2`, CPU-only).
