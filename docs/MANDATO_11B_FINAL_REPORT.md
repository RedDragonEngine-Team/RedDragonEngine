# MANDATO 11B — REPORT FINALE: FULL RUNTIME INTEGRATION, GPU ACCELERATION & LEGACY ELIMINATION

**Data**: 2026-12-09  
**Repository**: `RedDragonEngine` (branch `main`)  
**Hardware di test**: Laptop 11th Gen Intel Core i5-1145G7 (4C/8T @ 2.60 GHz), 15.73 GB RAM, Intel Iris Xe Graphics (Driver `32.0.101.7088`, Vulkan 1.3), Monitor 1920×1080 @ 60 Hz, Windows 11, `rustc 1.100.1` / `cargo 1.100.1`.  
**Baseline di riferimento**: `docs/MANDATO_11_POST_AUDIT_REPORT.md` (`1d2964e`) e baseline P0 (`bf4027e`).

---

## 1. Architettura Prima vs Dopo (Mandato 11 → Mandato 11B)

| Sottosistema | Prima (fine Mandato 11) | Dopo (Mandato 11B) |
|---|---|---|
| **Asset Store (`§2`)** | Doppio contenitore: `AssetRegistry` + `EngineContext::meshes` (`HashMap<String, MeshData>`) con **57 scritture e 39 letture legacy** (96 punti). | **`EngineContext::meshes` eliminato definitivamente.** Unico store autorevole `AssetRegistry` (`insert_mesh`, `insert_mutable_mesh`, `get_mesh_shared`, `with_mesh_mut` copy-on-write). **0 scritture/letture legacy residue.** |
| **GPU-Driven Rendering (`§1`)** | `RenderSceneCache` popolava `GpuInstanceRecord` su CPU, ma tutte le draw call passavano dal loop tradizionale `vkCmdDrawIndexed`. | **`GpuDrivenVulkanPass`** attivo nel renderer Vulkan reale (`crates/engine_render/src/vulkan/gpu_driven_pass.rs`): SSBO persistente (16.384 istanze), upload incrementale con hash, compute shader SPIR-V `cs_cull_compact`, barrier `COMPUTE -> DRAW_INDIRECT \| VERTEX_SHADER`, esecuzione reale `vkCmdDrawIndexedIndirect` con fallback hardware automatico. |
| **Render Graph (`§9`)** | `RenderGraph` solo testato isolatamente su CPU (`L2`). | `RenderGraph::default_pbr_pipeline(w, h).compile()` integrato in `VulkanRenderer::render_frame` con pubblicazione dei passaggi attivi (`ShadowAtlas`, `SkyDome`, `OpaquePBR_GI`, `PostFX_ToneMap`, `EditorUI_Overlay`). |
| **Upload GPU Asincroni (`§7`)** | `AsyncUploadScheduler` presente, ma upload mesh/UI attendevano `wait_for_fences` sincrono per singola mesh. | **`VulkanStagingRing`** (`crates/engine_render/src/vulkan/staging_ring.rs`): ring buffer persistente mappato da **16 MiB** con 4 slot di trasferimento controllati in modo **non bloccante** tramite `device.get_fence_status()`. Integrato in `ensure_mesh_uploaded()` e `render_frame.rs` (`0` backpressure waits nel benchmark live). |
| **GPU Skinning (`§8`)** | Shader UBO skinning presente, ma editor/runtime usavano percorsi sparsi o deformazione CPU. | Compute shader `GPU_SKINNING_COMPUTE_WGSL` compilato e verificato in SPIR-V + wiring diretto di `upload_skin_matrices(&skin_mats, true)` in `engine_runtime/src/main.rs` e `engine_editor/src/app/zombie_enemy.rs` (con fallback CPU preservato). |
| **ECS & `WorldAccel` (`§6`)** | `WorldAccel` lazy riduceva lo spawn, ma la prima query ricostruiva `HashMap<String, Vec<EntityId>>` con allocazioni heap causando spike. | `WorldAccel` riscritto con `IdBucket` inline (`Single`/`Multi`), hashing FNV-1a 64-bit (`by_name_hash`, `indexed_name_hash_of`), mappe sparse per tag/parent e `World::prepare_indexes()` per pre-build in fase di streaming. |
| **Unified `GameSession` (`§3`)** | Condivideva solo `DestructionPipeline` e `ImpactRecorder`. | Esteso con `SessionInputState`, `SessionPlayerState` (`PlayerController`, `Camera`, `UniversalCombatant`, `ComboGraphAsset`) e `step_player_gameplay()`, con test di equivalenza bit-exact PIE vs Standalone. |
| **Plugin & Editor (`§5`)** | `engine_runtime` e `engine_cli` compilabili senza plugin; `engine_editor` accoppiato direttamente ai plugin. | Aggiunto `EditorExtensionRegistry` generico in `engine_core::plugin_sdk` + `EngineContext::editor_extensions` (pannelli, menu, toolbar, importer, asset type, comandi). `engine_runtime` e `engine_cli` verificati `--no-default-features`. |
| **Profiler & Validazione GPU (`§11–§12`)** | Profiler misurava CPU/wait, ma mancava benchmark Vulkan live end-to-end e report strutturato MCP. | Aggiunti `upload_wait_ms`, `Profiler::export_structured_report()`, azioni Flight Recorder su MCP `engine.get_profiler`, e comando reale **`engine-cli bench-vulkan`** per misure Vulkan 1.3 end-to-end su GPU fisica. |

---

## 2. Elenco delle Migrazioni Completate e Percorsi Legacy Eliminati

### Commit incrementali su `main`
1. `2e7eb12` — **§2 Asset Store**: Rimozione totale del campo `pub meshes: Arc<RwLock<HashMap<String, MeshData>>>` da `EngineContext`. Migrazione di **35 file** in tutti i crate (`engine_core`, `engine_assets`, `engine_physics`, `engine_world`, `engine_render`, `engine_editor`, `engine_runtime`, `engine_ai`, `engine_cli`) verso `AssetRegistry`. Aggiornamento di `PhysicsWorld::sync_world_static_colliders*`, `CharacterCollider::gather_world_obstacles`, `TiledNavMesh::rebuild_region_from_geometry` e `viewport_helpers` per leggere `&AssetRegistry` senza clonazioni.
2. `4eb7473` — **§6 ECS `WorldAccel`**: Sostituzione delle strutture `String`/`Vec` in `WorldAccel` con `IdBucket` inline + FNV-1a 64-bit e introduzione di `World::prepare_indexes()`.
3. `f04ef29` — **§1 & §9 GPU-Driven + RenderGraph**: Nuovo modulo `crates/engine_render/src/vulkan/gpu_driven_pass.rs` (`GpuDrivenVulkanPass`, `GPU_CULL_COMPACT_WGSL` → SPIR-V, `vkCmdDispatch`, barrier, `vkCmdDrawIndexedIndirect`) + esecuzione live `RenderGraph::default_pbr_pipeline` in `render_frame.rs`.
4. `62a3941` — **§7 & §8 Staging Ring + GPU Skinning**: Nuovo `VulkanStagingRing` 16 MiB non bloccante (`get_fence_status`), `upload_wait_ms` nel profiler, `GPU_SKINNING_COMPUTE_WGSL` + wiring `upload_skin_matrices` in runtime ed editor.
5. *(Commit finale 11B)* — **§3, §5, §11, §12, §13, §16**: `GameSession` player/combat unification + test bit-exact, `EditorExtensionRegistry`, `Profiler::export_structured_report()` + MCP Flight Recorder, `engine-cli bench-vulkan`, aggiornamento `docs/feature_registry.json` e questo report.

### Conteggio scritture/letture legacy residue
- **`ctx.meshes.write()` / `ctx.meshes.read()`**: **0** (era 57 scritture + 39 letture = 96 siti).
- **Accoppiamento concreto plugin in `engine_runtime` / `engine_cli`**: **0** (entrambi compilano puliti con `--no-default-features`).
- **Accoppiamento concreto plugin UI in `engine_editor`**: **~50 punti residui** (pannelli egui diretti verso `plugin_prerendered_bg` e `plugin_survival_horror`). L'infrastruttura `EditorExtensionRegistry` è ora pronta in `engine_core` per la migrazione progressiva dei pannelli senza rotture.
- **GameSession in `pie_loop.rs` / `action_rpg_pie.rs` / `engine_runtime/src/main.rs`**: Il core `SessionPlayerState` / `step_player_gameplay()` è unificato e verificato bit-exact; la migrazione completa di tutti i rami AI/veicoli/VFX dell'editor continua incrementalmente sopra `GameSession`.

---

## 3. Benchmark Live Vulkan 1.3 su GPU Reale (§12)

Eseguito tramite `target\release\engine-cli.exe bench-vulkan --out docs/benchmarks/mandato11b_after/vulkan_live_benchmark.json` su **Intel(R) Iris(R) Xe Graphics** (`1280×720`, driver `32.0.101.7088`).

- **Present Mode supportati dal driver**: `["IMMEDIATE", "FIFO"]` (`MAILBOX` e `FIFO_RELAXED` non esposti dal driver Intel su questo display; nessun fallback silenzioso non dichiarato).
- **`multiDrawIndirect` hardware**: `true`.
- **Render Graph attivo per frame**: `["ShadowAtlas", "SkyDome", "OpaquePBR_GI", "PostFX_ToneMap", "EditorUI_Overlay"]`.
- **Staging Ring**: `3` submit asincroni, **`0` backpressure waits** in tutti gli scenari.

| Scenario (`1280×720`, Iris Xe) | Present Mode | FIF | GPU-Driven | FPS Medi | Frame Avg (ms) | P50 (ms) | P95 (ms) | P99 (ms) | 1% Low (FPS) | GPU TS (ms) | Fence Wait (ms) | Acquire Wait (ms) | Limiter Sleep (ms) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `minimal_vsync_fifo_2fif` | `FIFO` | 2 | Sì | **60.07** | 16.63 | 16.71 | 18.38 | 19.84 | 50.41 | 1.24 | 0.004 | 16.233 | 0.000 |
| `minimal_unlimited_2fif` | `IMMEDIATE` | 2 | Sì | **517.43** | 1.93 | 1.85 | 2.57 | 2.90 | 344.78 | 1.22 | 1.602 | 0.001 | 0.000 |
| `minimal_custom_cap_120fps_2fif` | `IMMEDIATE` | 2 | Sì | **119.83** | 8.334 | 8.334 | 8.335 | 8.335 | 119.97 | 1.15 | 0.003 | 0.004 | 8.120 |
| `scene_1000_traditional_cpu_cull_2fif` | `IMMEDIATE` | 2 | No | **106.49** | 9.37 | 10.15 | 12.77 | 13.25 | 75.49 | 8.18 | 7.582 | 0.002 | 0.000 |
| `scene_1000_gpu_driven_indirect_2fif` | `IMMEDIATE` | 2 | **Sì** | **150.58** | **6.62** | **6.56** | **7.78** | **8.38** | **119.33** | **5.12** | **4.425** | 0.003 | 0.000 |
| `scene_1000_gpu_driven_1fif` | `IMMEDIATE` | 1 | Sì | **151.36** | 6.59 | 6.44 | 7.94 | 9.50 | 105.30 | 5.12 | 4.561 | 0.007 | 0.000 |
| `scene_1000_gpu_driven_3fif` | `IMMEDIATE` | 3 | Sì | **156.67** | 6.36 | 5.87 | 9.51 | 10.94 | 91.41 | 6.28 | 4.038 | 0.006 | 0.000 |

### Analisi Chiave dei Risultati GPU
1. **Zero limiti FPS arbitrari in Unlimited**: passando da `FIFO` (60.07 FPS, `acquire_wait = 16.23 ms`) a `IMMEDIATE` uncapped si raggiungono **517.43 FPS** (+761%, `1.93 ms/frame`, `1% Low = 344.78 FPS`).
2. **Frame Cap Personalizzato di Precisione**: a 120 FPS il pacing mantiene `P50 = 8.334 ms`, `P99 = 8.335 ms` (`1% Low = 119.97 FPS`), con `limiter_sleep = 8.12 ms` chiaramente separato dal tempo CPU/GPU.
3. **GPU-Driven Compute Culling + `vkCmdDrawIndexedIndirect` vs Tradizionale (1.000 istanze)**:
   - **+41.4% FPS medi** (`106.49` → **`150.58 FPS`**).
   - **-37.4% GPU execution time** (`8.18 ms` → **`5.12 ms`**).
   - **-36.7% P99 frame time** (`13.25 ms` → **`8.38 ms`**) e **+58.1% 1% Low FPS** (`75.49` → **`119.33 FPS`**).
   - Evidenza esecuzione GPU reale: `dispatched_instances = 1001`, **`gpu_visible_instances = 695`** (**306 istanze cullate direttamente dal compute shader `cs_cull_compact` su GPU**), `total_indirect_draws = 140.320` comandi `vkCmdDrawIndexedIndirect`.
4. **Confronto 1 vs 2 vs 3 Frames in Flight**:
   - **2 FIF** (default) offre il miglior frame pacing e `1% Low` (**119.33 FPS**, `P99 = 8.38 ms`).
   - **3 FIF** massimizza il throughput medio (**156.67 FPS**, `fence_wait = 4.04 ms`) ma aumenta la varianza `P99` (`10.94 ms`).
   - **1 FIF** riduce la latenza di coda (`P50 = 6.44 ms`) con `1% Low = 105.30 FPS`.

---

## 4. Benchmark CPU & ECS Comparativi (`--release`, i5-1145G7)

Fonte: `docs/benchmarks/mandato11b_after/arch_after.json` confrontato con P0 e fine Mandato 11.

| Metrica | Baseline P0 | Fine Mandato 11 | Mandato 11B | Delta vs P0 | Delta vs M11 |
|---|---:|---:|---:|---:|---:|
| `ecs.spawn_10k_ms` | 34.36 ms | 17.64 ms | **13.79 ms** | **-59.9% (2.49×)** | **-21.8%** |
| `ecs.find_by_name_1k_ms` *(incl. 1ª query)* | 12.70 ms | 13.15 ms | **7.27 ms** | **-42.8%** | **-44.7%** |
| `ecs.find_by_tag_200_ms` | 22.80 ms | 21.04 ms | **13.57 ms** | **-40.5%** | **-35.5%** |
| `ecs.world_matrix_10k_120f_avg_ms` | 0.851 ms | 0.600 ms | **0.525 ms** | **-38.3%** | **-12.5%** |
| `ecs.world_matrix_10k_120f_p99_ms` | 7.430 ms | 1.260 ms | **0.807 ms** | **-89.1%** | **-36.0%** |
| Workload combinato (`spawn + name + tag`) | 69.86 ms | 51.83 ms | **34.63 ms** | **-50.4%** | **-33.2%** |
| `profiler_overhead` (`per_frame_us`, 25 scope) | 7.04 µs | 5.12 µs | **5.38 µs** | **-23.6%** | +5.1% *(include `upload_wait_ms`)* |

---

## 5. Analisi RAM, VRAM, Draw Call e Streaming

- **RAM (Asset Store Unico)**: l'eliminazione di `EngineContext::meshes` azzera la doppia copia RAM di ogni mesh caricata (prima duplicata sia in `AssetRegistry` sia in `ctx.meshes`). `AssetRegistry::insert_mesh` deduplica per `ContentHash` (blake3): 1.000 istanze/alias della stessa geometria occupano **1 solo `Arc<MeshData>`**; le modifiche distruttive usano `with_mesh_mut()` (copy-on-write via `Arc::make_mut`).
- **VRAM**: nel benchmark live a 1.000 istanze con geometry sharing, la memoria device-local allocata per i vertex/index buffer è `0.026 MB` (più il ring persistente di staging da `16 MiB` host-visible e gli SSBO persistenti da 16k istanze del `GpuDrivenVulkanPass`).
- **Streaming**: `VulkanStagingRing` sottopone i trasferimenti su 4 slot con fence polling non bloccante (`get_fence_status`), eliminando gli stalli `queue_wait_idle()` per ogni nuova mesh. Nel benchmark live: `3` submit asincroni, `0` attese di backpressure.

---

## 6. Matrice di Maturità Verificata (L0–L6, §13)

| ID | Sottosistema | Livello | Evidenza Reale Verificata |
|---|---|---:|---|
| `CORE-001` | ECS World + FNV-1a `WorldAccel` + `prepare_indexes()` | **L6** | Benchmark `--release` (`spawn_10k = 13.79ms`, `world_matrix P99 = 0.807ms`), 42/42 test `engine_core`. |
| `ARCH-002` | Asset Store Unico (`AssetRegistry`, 0 legacy `ctx.meshes`) | **L6** | `EngineContext::meshes` rimosso, 96 siti migrati, deduplicazione blake3 verificata, full workspace test green. |
| `RENDER-002` | GPU-Driven Compute Culling + `vkCmdDrawIndexedIndirect` + `RenderGraph` | **L6** | Benchmark Vulkan 1.3 live su Intel Iris Xe (`150.58 FPS` vs `106.49 FPS`, `695/1001` GPU-culled, 5 pass RenderGraph). |
| `PERF-001` | PresentMode, Multi-Frame 1–3 FIF, `VulkanStagingRing`, Profiler + MCP | **L6** | Benchmark live (`517.43 FPS` uncapped, `119.83 FPS` cap `P99 8.335ms`, `0` backpressure waits, `5.38µs` overhead). |
| `GAMEPLAY-002` | `GameSession` unificato + Combat/GAS + Kick/Punch distinti | **L4/L5** | Test bit-exact `pie_and_standalone_gameplay_input_sequence_are_bit_exact` + test suite completa `engine_gameplay`. |
| `ARCH-001` | Plugin SDK + `EditorExtensionRegistry` + Build Plugin-Free | **L4** | `engine_runtime` e `engine_cli` compilano con `--no-default-features`; `engine_editor` ha ancora ~50 punti UI da migrare. |
| `RENDER-VG/VT` | Virtual Geometry (`meshlets.rs`) & Virtual Texturing (`virtual_texture.rs`) | **L2** | **Esplicitamente L2** (per §10): verificati solo con test/benchmark CPU, non ancora collegati al draw loop Vulkan live. |

---

## 7. Problemi Aperti e Limitazioni Dichiarate (§15–§16)

1. **Progetti esterni non presenti su questo laptop**: `MetallariVsTruzzi` e i relativi asset/scene (`items.json`, `abilities.json`, personaggi/mappe reali) non sono presenti su questo PC portatile; i test di gameplay end-to-end sono stati validati su scene procedurali/sintetiche dell'engine e test di equivalenza deterministici.
2. **Vulkan Validation Layers SDK non installato localmente**: il laptop di test dispone del driver Vulkan 1.3 Intel Iris Xe (`32.0.101.7088`) ma non del LunarG Vulkan SDK (`VK_LAYER_KHRONOS_validation`); la verifica con validation layers attivi resta da eseguire su workstation con SDK installato.
3. **Virtual Geometry & Virtual Texturing (§10)**: mantenuti consapevolmente a `L2` per dare priorità alla stabilizzazione del renderer GPU-driven indiretto e dello staging ring.
4. **Plugin UI in `engine_editor` (§5)**: `EditorExtensionRegistry` è stato implementato in `engine_core` ed esposto su `EngineContext`, mentre i ~50 riferimenti UI diretti a `plugin_prerendered_bg` e `plugin_survival_horror` dentro `engine_editor` restano da migrare progressivamente.
5. **Multi-Draw Indirect Count (`vkCmdDrawIndexedIndirectCount`)**: il `GpuDrivenVulkanPass` usa attualmente `vkCmdDrawIndexedIndirect` con buffer compattato su GPU; il passo successivo è raggruppare per mesh/material bucket e passare a `vkCmdDrawIndexedIndirectCount` dove supportato.
6. **GPU Skinning Compute Dispatch**: `GPU_SKINNING_COMPUTE_WGSL` è compilato e verificato in SPIR-V e il path GPU UBO (`upload_skin_matrices`) è collegato in runtime ed editor, mentre il dispatch compute diretto verso vertex buffer deformato su GPU rimane opzionale rispetto al vertex-shader UBO skinning.
