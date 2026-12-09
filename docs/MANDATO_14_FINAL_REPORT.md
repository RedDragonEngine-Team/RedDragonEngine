# MANDATO 14 — ENGINE-WIDE ARCHITECTURAL AUDIT, REENGINEERING, RESOURCE MANAGEMENT & PERFORMANCE — FINAL REPORT

- **Branch**: `modifiche-marco`
- **Base Commit**: `79ac001` (Mandato 13B)
- **Hardware / Environment**: Windows 11, 11th Gen Intel Core i5-1145G7 (4C/8T), 15.73 GB RAM, Intel(R) Iris(R) Xe Graphics (Vulkan 1.3), Rust `1.100.1` (`--release`).

---

## 1. Architettura Precedente vs Architettura Risultante

- **Workspace**: 16 crate coerenti (`14` engine crates + `2` plugin opzionali `plugin_prerendered_bg`, `plugin_survival_horror`), zero proliferazione di nuovi crate.
- **Safety (`unsafe`)**: Ridotti i blocchi `unsafe` non-Vulkan da `8` a `2` (`LiveAudioMixer` real-time audio callback `Send`/`Sync`), eliminando tutti i 4 blocchi `unsafe` in `engine_scripting` (`PureMemoTable`). I restanti `57` blocchi `unsafe` sono confinati esclusivamente alle chiamate FFI Vulkan (`ash`) in `engine_render`.
- **Resource & Memory Management**: Esteso l'unico `AssetRegistry` autorevole (`crates/engine_core/src/asset_registry.rs`, zero manager paralleli) con:
  - `release_unpinned_scene_assets()` per rilascio deterministico al cambio scena (verificato 0% leak su 50 transizioni consecutive).
  - `begin_in_flight_load()` / `finish_in_flight_load()` per coalescing delle richieste asincrone concorrenti.
  - `MemoryInspectorSnapshot` reale (RAM corrente, picco RAM, alias deduplicati, byte risparmiati, top asset più costosi, hit/miss/eviction).
- **UI → Vulkan Conversion**: Eliminata la duplicazione `N×` dei vertici multi-batch in `paint_batches_to_clipped_primitives` tramite slicing stretto `[min_v..=max_v]` + rebasing degli indici.

---

## 2. Grafo delle Dipendenze Prima e Dopo

- **Strati verificati automaticamente** (`crates/engine_core/src/tests_architecture.rs`):
  - `engine_core` → **0** dipendenze verso layer superiori (`engine_render`, `engine_physics`, `engine_gameplay`, `engine_ui`, `engine_editor`, `engine_runtime`).
  - `engine_ui` → **0** dipendenze verso `engine_gameplay`, `engine_render`, `engine_editor`, plugin o runtime browser (`cef`, `electron`, `webkit`, `chromium`).
  - `engine_runtime` → **0** dipendenze verso `engine_editor`; plugin rigorosamente `optional = true`.
- **Dipendenze duplicate transitorie rilevate via `cargo tree --duplicates`**:
  - `base64` (`0.13.1` via `gltf` vs `0.21.7` via `ron`), `bitflags` (`1.3.2` via `symphonia-core` vs `2.13.2`), `bit-vec` (`0.7.0` via `rapier3d` vs `0.8.0`), `getrandom` (`0.2.17` via `rand_core` vs `0.4.3`), `hashbrown` (`0.16.1` vs `0.17.2`). Sono tutte transitive da ecosistemi terzi (`gltf`, `rapier3d`, `symphonia`); nessuna dipendenza diretta duplicata nel workspace `Cargo.toml`.

---

## 3. Elenco Completo delle Criticità Identificate e Classificazione (§27)

| ID | Criticità | Gravità | File / Sistema | Classificazione |
|---|---|---|---|---|
| **M14-01** | `PureMemoTable` usava `UnsafeCell` + `unsafe impl Sync` con accesso `&mut *` da metodo `&self` (`eval_data_input`) -> potenziale UB/data race su accesso concorrente. | **Critica (Soundness)** | `engine_scripting/src/lib.rs`, `runtime.rs` | **Confermata e corretta** (sostituito con `parking_lot::Mutex` sicuro, 4 blocchi `unsafe` rimossi) |
| **M14-02** | `paint_batches_to_clipped_primitives` clonava l'intero vertex buffer per ogni batch (`5×` copie su HUD multi-batch). | **Alta (Perf/VRAM)** | `engine_cli/src/bench_ui.rs` | **Confermata e corretta** (slicing `[min_v..=max_v]` + index rebase: **+6.5% FPS**, `1016.99 FPS` vs `954.70 FPS`) |
| **M14-03** | Benchmark `bench-ui` privo di `std::hint::black_box` e senza distinzione tra query `VirtualTable` e materializzazione + layout delle righe visibili. | **Alta (Rigore Benchmark)** | `engine_cli/src/bench_ui.rs` | **Confermata e corretta** (`black_box` aggiunto ovunque; `materialize_and_layout_us` misurato separatamente: `72.3 µs` su 1M righe) |
| **M14-04** | Mancanza di rilascio deterministico degli asset unpinned al cambio scena, coalescing richieste in-flight e `MemoryInspectorSnapshot` unificato in `AssetRegistry`. | **Alta (Memoria)** | `engine_core/src/asset_registry.rs` | **Confermata e corretta** (`release_unpinned_scene_assets`, `begin_in_flight_load`, `memory_inspector_snapshot`, test anti-leak 50 cicli) |
| **M14-05** | 5 warning di compilazione in `engine_editor` in modalità `--no-default-features`. | **Media (Qualità)** | `engine_editor/src/app/{panels/side_panels.rs, pie_loop.rs, horror_intro_cutscene.rs}` | **Confermata e corretta** (**0 warning** su editor, runtime e CLI `--no-default-features`) |
| **M14-06** | `TextureHandle` e `ColliderHandle` dichiarati in `AssetRegistry` ma residenza GPU texture/collider ancora gestita nei rispettivi moduli (`engine_render`, `engine_physics`). | **Media (Architettura)** | `engine_core/src/asset_registry.rs`, `engine_render`, `engine_physics` | **Confermata e parzialmente corretta** (contratto handle + mesh residency/eviction/inspector consolidati; unificazione texture/collider pianificata per il prossimo mandato) |
| **M14-07** | Dipendenze transitive duplicate (`base64`, `bitflags`, `getrandom`, `hashbrown`) indotte da crate esterni (`gltf 1.4`, `rapier3d 0.22`, `symphonia 0.5`). | **Bassa (Build)** | `Cargo.lock` | **Confermata e ancora aperta** (dipende dagli upgrade upstream dei crate esterni) |
| **M14-08** | Vulkan Validation Layers (`VK_LAYER_KHRONOS_validation`, Synchronization & GPU-Assisted validation). | **Alta (Correttezza GPU)** | `engine_render` | **Non verificabile nell'ambiente disponibile** (LunarG Vulkan SDK non installato localmente; `vulkaninfo --summary` riporta `Instance Layers` vuoti) |
| **M14-09** | Soak test 30–60 minuti con finestra visibile e profilazione su asset reali di *Metallari vs Truzzi*. | **Media (Validazione)** | Workstation dedicata | **Non verificabile nell'ambiente disponibile** (asset del progetto non presenti su questo laptop; test eseguiti su finestra nascosta `.with_visible(false)` per scelta esplicita dell'utente) |

---

## 4. Benchmark Prima e Dopo (`--release`, `docs/benchmarks/mandato14_ui_bench.json`)

| Metrica | Prima (Mandato 13B) | Dopo (Mandato 14, `black_box` + tight vertex slice) | Delta |
|---|---:|---:|---:|
| **Vulkan GPU `vulkan_ui_high_density_mmo_hud`** (57 widget, 5 draw call) | `954.70 FPS` (`P50 1.05 ms`) | **`1016.99 FPS`** (`P50 0.948 ms`, GPU `0.521 ms`) | **+6.5% FPS / -9.7% P50** |
| **Vulkan GPU `vulkan_ui_1000_widgets`** (1 draw call) | `989.68 FPS` (`P50 1.01 ms`) | **`989.96 FPS`** (`P50 0.984 ms`, GPU `0.540 ms`) | Stabile (`< 1 ms`) |
| **Vulkan GPU `vulkan_ui_10000_widgets`** (1 draw call, 79,620 vertici) | `287.87 FPS` (`GPU 0.869 ms`) | **`258.69 FPS`** (`GPU 0.825 ms`) | GPU `-5.1%`. La causa del calo degli FPS non è stata isolata. |
| **10,000 widget static cache hit** (con `black_box`) | `0.010 µs` (senza `black_box`) | **`0.010 µs`** (layout) / **`0.013 µs`** (paint) | Confermato reale |
| **10,000 widget 1% dirty partial patch** | `0.0237 ms` | **`0.0204 ms`** | **-13.9%** |
| **VirtualTable 1,000,000 righe** | `0.586 µs` (solo query) | **`0.242 µs`** (query) + **`72.3 µs`** (materialize + layout 31 cmd) | Separato onestamente |
| **LiveChart 100k downsample -> 512 pts** | `132.2 µs` | **`94.8 µs`** | **-28.3%** |
| **Scene-switch leak test (50 cicli)** | Non testato | **`0` byte leak** (`used_ram_bytes == baseline`) | Verificato |
| **Dimensione binario `engine-runtime.exe` (`--no-default-features`)** | `13.88 MB` | **`13.89 MB`** (`14,566,912` byte) | Invariato / minimale |
| **Warning compilazione (`--no-default-features` editor/runtime/cli)** | `5` warning | **`0` warning** | **-100% warning** |

---

## 5. Test e Verifiche Eseguite

- `cargo test --workspace -- --test-threads=4`: **100% PASS** su tutti i 16 crate (inclusi i nuovi guardrail `test_mandato_14_runtime_isolation_and_scene_switch_memory_reclamation`).
- `cargo check -p engine_editor --no-default-features`: **PASS (0 warning)**.
- `cargo check -p engine_runtime --no-default-features`: **PASS (0 warning)**.
- `cargo check -p engine_cli --no-default-features`: **PASS (0 warning)**.

---

## 6. Priorità Tecniche per i Mandati Successivi

1. Eseguire `RDE_VK_VALIDATION=1` su workstation con LunarG Vulkan SDK installato per chiudere **M14-08**.
2. Completare la migrazione di `TextureHandle` e `ColliderHandle` dentro le tabelle di residenza/eviction di `AssetRegistry` (**M14-06**).
3. Eseguire soak test di 30–60 minuti sugli asset reali di *Metallari vs Truzzi* (**M14-09**).
