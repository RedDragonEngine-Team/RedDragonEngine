# MANDATO 29 — Persistent Execution Tracker

**Baseline:** commit `ad76ed5` (`main`) · **Workstation:** AMD Ryzen 9 9900X · 64 GB RAM · NVIDIA RTX 5060 Ti 16 GB · Vulkan 1.4.357  
**Scope:** Esclusivamente RedDragonEngine (`MetallariVsTruzzi` escluso). Nessun `git push` senza autorizzazione.

| Workstream | Macro-Area | Stato | Evidenze Target |
|---|---|---|---|
| **WS0** | Tracker Persistente | **In corso** | `docs/MANDATO_29_EXECUTION_TRACKER.md` |
| **WS1a** | Chiusura Hi-Z → Real Draw Filtering | **In corso** | `render_frame.rs` salta realmente le istanze occluse da `last_hiz_visibility` |
| **WS1b** | Benchmark Offscreen Nativo 720p–4K | Pending | `--benchmark-offscreen` con `ensure!(actual == requested)` + JSON/CSV in `docs/benchmarks/mandato29/` |
| **WS1c** | DragonWater Live nello Showcase | Pending | `generate_water_grid_mesh` + `DragonWaterPreset` renderizzati live nell'ambiente Water Laboratory |
| **WS2** | DragonGeometry + Clustered Lighting & ReSTIR-Lite | Pending | `clustered_lighting.rs` (3D froxel + ReSTIR-Lite) + test GPU RTX 5060 Ti |
| **WS3** | DragonShadows VSM Page Table + DragonDecals | Pending | VSM page table in `shadow_cache.rs` + `decals.rs` pooling/OBB |
| **WS4** | DragonTransparency WBOIT + Dynamic Weather + Editor UI | Pending | `oit.rs` GPU test + `DynamicWeatherController` + Water/PostProcess Inspector in `engine_editor` |
| **WS5** | Validazione Completa & Report Finale | Pending | Release build/test 100% verdi, 15/15 GPU tests, benchmark offscreen, `MANDATO_29_REDDRAGONENGINE_NEXT_GENERATION_GRAPHICS.md` |
