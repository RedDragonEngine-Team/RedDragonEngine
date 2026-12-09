# DragonScript & Blueprint 2.0 — Manuale Operativo

Guida tecnica all'ecosistema di visual scripting, sandbox, debugging, profiling, persistenza, schema machine-readable, Content Pack ufficiale e Playground interattivo di **RedDragonEngine**.

## 1. Architettura e Moduli Principali
- **Graph & Runtime** (`crates/engine_scripting/src/lib.rs`, `runtime.rs`): grafo tipizzato JSON, cache pre-indicizzata (`CompiledGraphCache`), funzioni, macro, event graph multipli, dispatcher, interfacce BPI, timer (`FTimerManager`) ed Enhanced Input.
- **Sandbox, Debugger & Profiler** (`crates/engine_scripting/src/sandbox.rs`):
  - `ScriptTrustLevel`: `EngineInternal`, `ProjectAuthor` (default), `ModSandbox`, `Untrusted`.
  - `ExecutionBudget`: limiti configurabili per `max_exec_steps`, `max_data_depth`, `max_data_nodes`, `max_wall_time_us`, `allow_world_mutation`, `allow_hooks`, `allow_filesystem`, `allow_network`, `allow_process_exec`.
  - `GraphDebuggerState`: breakpoint per nodo, pausa/ripresa (`resume()`), passo singolo (`step_over()`), watch list e trace di esecuzione (64 entry).
  - `GraphRuntimeProfiler`: conteggio chiamate, microsecondi totali/massimi per nodo, `hotspots(n)`, `heatmap_intensity(node_id)` e registro `SandboxViolation`.
- **Persistenza & Networking Readiness** (`sandbox.rs`, `BlueprintVariable`):
  - Flag `save_game`, `transient`, `read_only` e metadati `ReplicationCondition` / `RpcMode`.
  - `capture_persistent_state(instance_id)` e `restore_persistent_state(&snapshot)` con schema versionato (`schema_version = 1`).
- **Schema Machine-Readable** (`crates/engine_scripting/src/schema.rs` → `docs/BLUEPRINT_SCHEMA_V1.json`):
  - Espone in JSON versionato tutti i 21 `PinType`, 91 nodi con pin reali, categorie, flag `is_pure` / `mutates_world` / `uses_hooks` e le 4 policy di trust per agenti AI (Codex, Gemini, Claude) e strumenti CLI/MCP.

## 2. Comandi CLI (`engine-cli`)
```powershell
# Esporta lo schema machine-readable v1
.\target\release\engine-cli.exe bp-schema --out docs/BLUEPRINT_SCHEMA_V1.json

# Valida un singolo file Blueprint offline (root + funzioni + macro + extra graphs)
.\target\release\engine-cli.exe bp-validate-file content/official/blueprints/BP_AutoDoor.bp.json

# Genera e verifica il Content Pack ufficiale da 100 Blueprint
.\target\release\engine-cli.exe bp-pack-generate --dir content/official/blueprints
.\target\release\engine-cli.exe bp-pack-verify --dir content/official/blueprints

# Esegue i benchmark reali di scalabilità runtime, graph e confronto Rust nativo
.\target\release\engine-cli.exe bench-dragonscript --out docs/MANDATO_20_BENCHMARK.json
```

## 3. Official Blueprint Content Pack (`content/official/blueprints/`)
Include **100 Blueprint reali, compilati e verificati a runtime** (`manifest.json` + 100 `.bp.json`) organizzati in:
- **Mechanisms & Hazards** (15): porte automatiche/con chiave, ascensore, piattaforma mobile, teletrasporto, leve, interruttori, pedane, trappole.
- **Pickups, Inventory & Economy** (15): medikit, energia, munizioni, chiavi, casse distruttibili, contenitori, inventario, negozio, crafting.
- **Combat, Abilities & Gameplay Effects** (18): combo 4 colpi, sfera caricata, onda d'urto, scudo, dash, doppio salto, parata, buff/debuff, VFX slash.
- **AI, Narrative & Quests** (14): pattuglia, inseguitore, torretta, boss, NPC, dialoghi a scelte, quest 3 obiettivi, XP/reputazione.
- **Vehicles, World, Camera, UI, Audio & Rules** (16): veicolo guidabile, semaforo, ciclo giorno/notte, meteo, HUD, menu, round, timer, camera shake.
- **7 Genre Mini-Game Sets** (21): Arena Fighter, Action RPG, Survival Horror, Racing, FPS, Platformer, Puzzle Game.

## 4. DragonScript Playground (`AVVIA_DRAGONSCRIPT_DEMO.bat`)
Avvio immediato su Windows:
```powershell
.\AVVIA_DRAGONSCRIPT_DEMO.bat
```
Oppure cattura screenshot Vulkan 1.3 headless/automatica:
```powershell
.\target\release\dragonscript-demo.exe --capture-demo docs/screenshots
```
Nell'interfaccia puoi esplorare i **15 Laboratori**, i **7 Mini-Game** e il **Pack da 100 Blueprint**, attivare eventi live, cambiare trust level della sandbox, impostare breakpoint sui nodi, osservare la heatmap del profiler, modificare variabili in tempo reale, testare snapshot persistenti e salvare varianti `.bp.json` in `examples/dragonscript_playground/saved_variants/`.
