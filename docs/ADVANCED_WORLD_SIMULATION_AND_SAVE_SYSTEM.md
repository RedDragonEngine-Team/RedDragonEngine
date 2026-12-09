# Advanced World Simulation, World Persistence & Save System (Mandato Operativo 09)

## 1. Audit & Architettura Prima / Dopo
- **Prima**:
  - `Entity` usava solo l'ID runtime `Uuid` rigenerato da `LevelStreamingManager::load_sublevel`, causando perdita di identità, posizione e danni di veicoli/oggetti allo scaricamento/ricaricamento di una regione.
  - I salvataggi erano dump JSON full-world sincroni senza checksum di integrità, senza rotazione `.sav.tmp` -> `.sav.bak` e senza migrazione di schema unificata.
  - Mancavano un `WorldTimeState` / `WorldSimulationScheduler` collegato a `EngineContext` e un bridge unificato per NPC/veicoli/eventi persistenti.
- **Dopo**:
  - **Identificatori & Politiche (`crates/engine_core/src/persistence_id.rs`, `world.rs`)**:
    - `PersistentId` (`blake3` deterministico `from_seed_key(namespace, key)` indipendente dall'ordine di spawn) + `PersistencePolicy` (`Persistent`, `SessionOnly`, `Temporary`, `ProceduralReproducible`, `Derived`, `SaveOnChange`, `NeverSave`).
  - **Save System Atomico, Incrementale & Recovery (`crates/engine_core/src/save_system.rs`)**:
    - `WorldSavePackage` (`schema_version = 2`, delta per `PersistentId`, `tombstones`, `WorldSavePreset`, checksum `blake3`).
    - Scrittura transazionale `save_atomic_verified` (`.sav.tmp` + `sync_all` + backup `.sav.bak` + rename atomico), recovery automatico su corruzione (`load_verified_with_recovery`), migrazione `v1 -> v2`, e `save_async`.
  - **Streaming Regionale Persistente (`crates/engine_core/src/level_streaming.rs`)**:
    - `unload_sublevel` salva trasformazioni e stato custom in `region_deltas` per `PersistentId`; `load_sublevel` filtra `tombstones` e ripristina posizione/danni dei veicoli e oggetti.
  - **Tempo Universale & Scheduler (`crates/engine_core/src/world_time.rs`)**:
    - `WorldTimeState` + `WorldCalendar` (catch-up limitato) + `WorldSimulationScheduler` (min-heap ad eventi su `EngineContext`).
  - **NPC, Veicoli ed Eventi Persistenti (`crates/engine_gameplay/src/world_persistence_bridge.rs`)**:
    - `PersistentNpcRecord` (routine offscreen), `PersistentVehicleRecord`, `WorldEventRegistry` (eventi non ripetibili persistenti).

## 2. Validazione & Benchmark
- `engine-cli bench-world-sim --out docs/benchmarks/world_sim_after.json`
- `engine-cli validate-world-sim --out docs/benchmarks/world_sim_validation_report.json`
