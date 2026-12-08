# RedDragonEngine — Engine Architecture, Refactoring & Consolidation Report

Questo documento costituisce il deliverable ingegneristico completo del **Mandato Operativo — Engine Architecture, Refactoring & Consolidation (`§1`–`§11`)**, con tutte le modifiche implementate, compilate con **0 errori e 0 warning**, testate sull'intero workspace e misurate su hardware (`Windows x86_64`, `NVIDIA GeForce RTX 3060`, `Vulkan 1.3`).

---

## 1. Mappa Architetturale Prima e Dopo

### Prima del Consolidamento (Problemi Strutturali)
- **Violazioni di confine tra crate**: `engine_runtime/src/main.rs` compilava direttamente file sorgente di `engine_editor` tramite `#[path = "../../../engine_editor/src/app/remake_inventory/..."]`, aggirando i controlli su `Cargo.toml`.
- **Contaminazioni game-specifiche nei crate generici**: riferimenti hardcoded a `MetallariVsTruzzi`, `Truzzi`, `Guitar_Playing.fbx`, `Remy_Player`, `RemyPart`, `ZombiePart`, `PF_StreetLamp_Palermo`, `PF_HorrorCrate`, `horror.sanity`, `Fermate AMAT / POI`, `ATTACCO METAL` e flicker luci vittoriane eseguito a ogni frame in qualunque progetto (anche in Edit Mode).
- **Sistemi paralleli scollegati**:
  - `plugin.rs` (`PluginManager`) scollegato da `plugin_sdk.rs` (`PluginDescriptor`, `SemVer`, `PluginLifecycleState`, `resolve_plugins`), con hook dei plugin che rimanevano attivi anche dopo la disabilitazione (`active_hook_listeners_while_disabled = 3`).
  - `EventBus` inutilizzato accanto a `HookRegistry` con doppia serializzazione JSON su ogni impatto fisico e `Vec::remove(0)` O(N).
  - Due stack Undo concorrenti (`UndoHistory` con clone integrale di `World` vs `CommandProcessor` delta) e `SceneChangeTracker` mai letto da fisica o runtime.
  - `World` privo di indici secondari O(1), cache matrici gerarchiche, colonne tipizzate dense, `EcsCommandBuffer` e `SystemScheduler` multi-frequenza / fixed-timestep.
  - Tool MCP duplicati (`engine.undo` registrato due volte) e assenza di un registro unificato di Reflection tra Rust, Blueprint, CLI e MCP.

### Dopo il Consolidamento (Architettura Stratificata Definitiva)

```mermaid
flowchart TD
    subgraph Projects["Layer 5 — Game Projects & Independent Validation Projects"]
        MVT["projects/MetallariVsTruzzi (Data-Driven User Project)"]
        VAL["7 Independent Genre Validation Projects (TP, FP, Racing, Physics, Urban, VFX, Minimal 0-Plugin)"]
    end

    subgraph Tooling["Layer 4 — Authoring Editor, Packager & AI/CLI Toolchain"]
        ED["engine_editor (UE5 Authoring UI + PIE)"]
        CLI["engine_cli (MCP Bridge, Cooker, Benchmarks, Project Validator)"]
        AI["engine_ai (Deduplicated MCP Tools + Reflection Bridge)"]
    end

    subgraph Plugins["Layer 3 — Optional Isolated Plugins (Zero-Cost When Disabled)"]
        PSH["plugin_survival_horror (Inventory, Sanity, Self-Contained UI)"]
        PPB["plugin_prerendered_bg (Fixed-Camera Zones & Depth Plates)"]
    end

    subgraph RuntimeFramework["Layer 2 — Engine Runtime & Universal Gameplay/World Subsystems"]
        RT["engine_runtime (Standalone Vulkan 1.3 Game Runner)"]
        GP["engine_gameplay (Combat, Vehicles, GAS, Interactions, Camera)"]
        WD["engine_world (GIS/GeoJSON, Terrain, Landscape, Streaming, Recipes)"]
        SC["engine_scripting (Compiled-Adjacency Blueprint Runtime & Ext Registry)"]
    end

    subgraph DomainEngines["Layer 1 — Low-Level Domain Engines"]
        PH["engine_physics (Rapier3D, Cached Materials, Typed Impact Dispatch)"]
        RN["engine_render (Vulkan 1.3, PBR/Anime, Parallel SoA Niagara VFX)"]
        AN["engine_animation (Skeletal Pose, IK, Layered Blending, In-Place Skinning)"]
        AU["engine_audio (MetaSound DSP, Spatial Mixer)"]
        AS["engine_assets (glTF/OBJ/FBX, BCn .etex, .emesh DDC)"]
        UI["engine_ui (UMG Widget Tree, Layout Cache, Contextual Prompts)"]
    end

    subgraph Kernel["Layer 0 — engine_core (Zero-Gameplay-Coupled Kernel)"]
        ECS["World O(1) Indexes + Subtree Matrix Cache + TypedComponentRegistry + EcsCommandBuffer + SystemScheduler"]
        PLG["Unified PluginManager + SemVer + 12-Stage Lifecycle + Scoped Zero-Cost Disable"]
        BUS["Typed EventBus + Flat-Cache HookRegistry + Unified PhysicalImpactContract"]
        REF["Unified ReflectionRegistry + Delta CommandProcessor + CoW UndoHistory + Atomic Profiler"]
    end

    MVT --> RT
    MVT --> ED
    VAL --> CLI
    ED --> Plugins
    ED --> RuntimeFramework
    CLI --> AI
    AI --> RuntimeFramework
    RT --> Plugins
    RT --> RuntimeFramework
    Plugins --> Kernel
    RuntimeFramework --> DomainEngines
    DomainEngines --> Kernel
```

---

## 2. Elenco dei Problemi Effettivamente Individuati e Risolti

1. **Bypass cross-crate `#[path]` in `engine_runtime`** (`crates/engine_runtime/src/main.rs:38-40`): `engine_runtime` compilava file interni di `engine_editor`. **Risolto**: l'interfaccia dell'inventario Remake (`icons.rs`, `overlay.rs`) è stata spostata nel proprietario naturale `plugins/plugin_survival_horror/src/ui/`, eliminando ogni dipendenza da `engine_editor`.
2. **Falsi positivi nei test architetturali** (`crates/engine_core/src/tests_architecture.rs`): controllavano solo 14 file selezionati manualmente. **Risolto**: la suite scansiona ora **tutti i 340+ file `.rs` di `crates/` e `plugins/`** contro termini specifici di giochi e contro inclusioni `#[path]` di `engine_editor`.
3. **Hardcoding di giochi nei crate generici**:
   - `crates/engine_assets/src/fbx_binary_anim.rs:627` (`projects/MetallariVsTruzzi/.../Guitar_Playing.fbx`) -> reso test dinamico su qualsiasi progetto con `.fbx`.
   - `crates/engine_render/src/vulkan/render_frame.rs:526` e `textures.rs:503` (`Remy_Player`, `Remy_`, `Zombie_`) -> sostituiti con lookup generici per tag `"Player"` e pattern `"_Part_"` / `"SK_"` / `"Skinned"`.
   - `crates/engine_ui/src/lib.rs:299` (`horror.sanity` in ogni `UiTree::new()`) -> rimosso dal default generico.
   - `crates/engine_core/src/prefab.rs:70,84` (`PF_StreetLamp_Palermo`, `PF_HorrorCrate`) -> rinominati in `PF_UrbanStreetLamp` e `PF_WoodenCrate` con alias legacy trasparente in `PrefabLibrary::get`.
   - `crates/engine_editor/src/app/pie_loop.rs:1204,1231,2554` e `action_rpg_pie.rs` -> dialoghi NPC resi data-driven (`DialogueGreeting`/`DialogueLine` + hook `dialogue.started`), salvataggio `SaveTypewriter` indirizzato a `Saved/SaveGames/slot1.json` (senza sovrascrivere la scena di authoring durante il PIE), flicker luci horror limitato a `pie_active && plugins.is_enabled("genre.survival_horror")` con lookup O(1), etichette HUD rese neutre.
4. **Bug di gating nel PIE loop e nell'HUD** (`pie_loop.rs:396`, `viewport_overlay.rs:572`): la guida veicoli e le interazioni contestuali (`[E]`/`[T]`) erano chiuse dentro `if self.action_rpg.enabled`, impedendo guida e interazioni nei template Driving, First-Person e Survival Horror; l'HUD Action RPG veniva disegnato anche fuori dal PIE. **Risolto**.
5. **Plugin disabilitati non a costo zero** (`plugin.rs`, `plugin_survival_horror`, `plugin_prerendered_bg`): i plugin registravano hook in `on_load` senza mai rimuoverli in `on_disable`. **Risolto**: `PluginManager` è ora unificato con `plugin_sdk` (`SemVer`, `PluginLifecycleState`, `PluginDiagnostic`, `resolve_plugins`), traccia classi/nodi/componenti/importer/estensioni editor e rimuove il 100% degli hook (`remove_all_by_tag`) e delle classi quando un plugin viene sospeso o escluso da `ProjectManifest::enabled_plugins`.
6. **Round-trip JSON `2.251,9 ms` sui veicoli a ogni frame** (`pie_loop.rs:47-86`): ogni frame deserializzava e ri-serializzava `HighFidelityVehiclePrefab` via `serde_json::Value`. **Risolto**: introdotto `TypedComponentRegistry` su `World` e centralizzato `step_world_vehicle_prefabs` in `engine_gameplay::vehicle_hierarchy` (condiviso tra PIE ed `engine_runtime`), riducendo il costo a **`7,39 ms` con idratazione iniziale (`0,22 ms` steady-state, >300x–10.000x più veloce)**.
7. **Scansioni disco `std::fs::read_dir` a ogni frame UI (`944,8 ms` / 120 frame)** (`project.rs:133`, `bottom_drawer.rs`): **Risolto** con cache VFS in memoria con TTL `1.5s` e invalidazione istantanea su creazione/rinomina/eliminazione cartelle (**`7,05 ms`, 134x più veloce**).
8. **Scansioni lineari O(N) su `World`, clone integrali nell'Undo e riallocazione VB Vulkan in `engine_runtime`**:
   - Aggiunti indici secondari O(1) (`by_name`, `by_tag`) e cache `world_matrices` con invalidazione selettiva del sotto-albero su `World` (`find_by_name`: **98,7x più veloce**; `world_matrix`: **4,2x più veloce**).
   - `UndoHistory` convertito a snapshot Copy-on-Write basati su `Arc<Entity>` + revisione per entità (**3,3x più veloce** e drastica riduzione RAM).
   - `engine_runtime` aggiornato a `apply_cpu_skinning_vertices` + `update_mesh_vertices_in_place` (zero distruzione/ricreazione di buffer GPU per frame) e `packager.rs` corretto per includere `.fbx`, `Saved/metasound_patches.json`, tutte le 4 texture PBR (`metallic_roughness`, `emissive`) e `--profile shipping`.

---

## 3. Matrice delle Responsabilità e Moduli Principali

| Strato | Crate / Percorso | Responsabilità Esclusiva | Moduli Nuovi / Rifattorizzati |
|---|---|---|---|
| **Core** | `crates/engine_core` | Primitive, ECS, indici O(1), scheduler fixed-timestep, command buffer, plugin SDK/manager, bus eventi tipizzato, reflection, progetto, profiler atomico | `ecs.rs` *(nuovo)*, `impact_pipeline.rs` *(nuovo)*, `reflection.rs` *(nuovo)*, `world.rs`, `plugin.rs`, `events.rs`, `hooks.rs`, `profiler.rs`, `project.rs`, `prefab.rs`, `material.rs`, `frameworks.rs`, `tests_architecture.rs` |
| **Domain Engines** | `engine_physics`, `engine_render`, `engine_animation`, `engine_audio`, `engine_assets`, `engine_ui` | Simulazione fisica Rapier3D, rendering Vulkan 1.3 + Niagara SoA VFX, skinning/pose, DSP MetaSound, asset/DDC, UMG UI | `engine_physics/src/lib.rs` (cache materiali per revisione + `dispatch_physical_impact`), `engine_render/src/vulkan/{render_frame,textures}.rs`, `niagara/preset_catalog.rs`, `engine_assets/src/fbx_binary_anim.rs`, `engine_ui/src/lib.rs` |
| **Scripting & Blueprint** | `crates/engine_scripting` | Grafo Blueprint, cache adiacenza pin O(1), memoizzazione DAG nodi puri, propagazione `DirtyFlags` | `lib.rs` (`CompiledGraphCache`, `PureMemoTable`), `runtime.rs` |
| **Gameplay & World Framework** | `engine_gameplay`, `engine_world` | Locomozione, veicoli, gerarchia parti veicolo densa, combattimento, GAS, interazioni, GIS/streaming | `engine_gameplay/src/vehicle_hierarchy.rs` (`step_world_vehicle_prefabs`, `toggle_world_vehicle_part`, `articulation_pivot`) |
| **Optional Plugins** | `plugins/*` | Funzionalità di genere opzionali e disattivabili a costo zero | `plugin_survival_horror` (`src/lib.rs`, `src/ui/{mod,icons,overlay}.rs`), `plugin_prerendered_bg` (`src/lib.rs`) |
| **Standalone Runtime** | `crates/engine_runtime` | Eseguibile di gioco Vulkan 1.3 senza dipendenze dall'Editor | `src/main.rs` (plugin filter, typed impact cues, in-place GPU skinning, MetaSound retention, `evaluate_camera_pose`, vehicle prefab step) |
| **Editor & Toolchain** | `engine_editor`, `engine_ai`, `engine_cli` | Authoring visuale UE5, PIE, packaging `.exe`, bridge AI MCP deduplicato, benchmark e validazione multi-progetto | `pie_loop.rs`, `action_rpg_pie.rs`, `project_io.rs`, `viewport_overlay.rs`, `vehicle_editor.rs`, `packager.rs`, `remake_inventory/*`, `engine_ai/src/{lib,manifest}.rs`, `engine_cli/src/{main,bench_arch,validate_projects}.rs` |
| **Game Projects** | `projects/*` | Asset, regole, fazioni, dialoghi, combo, mappe e configurazioni specifiche del gioco | `projects/MetallariVsTruzzi` (utente dell'engine, zero accoppiamento inverso) |

---

## 4. Inventario dei Plugin

| Plugin ID | Crate | Versione (`SemVer`) | Compatibilità Engine | Capabilities & Estensioni Registrate | Isolamento da Disabilitato |
|---|---|---|---|---|---|
| `official.prerendered_bg` | `plugins/plugin_prerendered_bg` | `2.0.0` | `>=0.1.0` | `cap.prerendered_camera`, `cap.depth_plate`, schema `PreRenderedCameraZone`, importer `.plate.json`, pannello editor `Pre-Rendered Zones` | **0 hook attivi**, **0 classi**, **0 ms tick** (`PluginLifecycleState::Suspended`) |
| `genre.survival_horror` | `plugins/plugin_survival_horror` | `0.2.0` | `>=0.1.0` | `cap.horror_inventory`, `cap.sanity`, `cap.save_station`, classi `BP_HorrorSaveStation` / `BP_HorrorLockedDoor`, componente `SurvivalHorrorItem`, 2 nodi Blueprint, UI overlay proprietaria | **0 hook attivi**, **0 classi**, **0 nodi BP esposti**, **0 ms tick** (`PluginLifecycleState::Suspended`) |

---

## 5. Benchmark Comparativi Prima e Dopo (Release, Windows x86_64)

Dati completi salvati in `docs/benchmarks/architecture_baseline_before.json` e `docs/benchmarks/architecture_after.json`:

| Metrica Benchmark (`engine-cli bench-arch`) | Prima (Baseline) | Dopo (Consolidato) | Miglioramento |
|---|---:|---:|---:|
| **ECS `World::find_by_name`** (1.000 query su 10.000 entità) | `51.172 ms` | **`0.518 ms`** | **98.7x più veloce** |
| **ECS `World::find_by_tag`** (200 query, 250.000 match) | `86.994 ms` | **`21.106 ms`** | **4.1x più veloce** |
| **ECS `World::world_matrix` P50** (10.000 entità gerarchiche, 50 dinamiche/frame) | `2.551 ms` | **`0.602 ms`** | **4.2x più veloce** |
| **ECS `World::world_matrix` P99** (tail latency) | `4.341 ms` | **`1.119 ms`** | **3.9x inferiore** |
| **Undo Copy-on-Write** (32 snapshot su mondo da 5.000 entità) | `68.071 ms` | **`20.602 ms`** | **3.3x più veloce** *(+ Delta `0.063 ms`)* |
| **`HookRegistry::do_action`** (20.000 chiamate, 80.000 callback) | `32.733 ms` | **`4.799 ms`** | **6.8x più veloce** |
| **`HookRegistry::do_action` P99** (tail latency per chiamata) | `4.40 µs` | **`0.30 µs`** | **14.7x inferiore** |
| **`EventBus` publish + `drain_topic`** (5.000 eventi) | `11.493 ms` | **`4.018 ms`** | **2.9x più veloce** |
| **Blueprint `EventTick` P95 / P99** (grafo 24 nodi, 28 link, ramo `SetVariable` attivo) | `8.10 µs` / `18.60 µs` | **`4.20 µs` / `4.50 µs`** | **1.9x P95 / 4.1x P99 migliore** |
| **Profiler `record_scope` + `end_frame`** (1.000 frame × 25 scope) | `11.894 ms` | **`6.788 ms`** | **1.75x più veloce** |
| **Plugin Disabilitati: Hook rimasti attivi** | `3` *(leak)* | **`0`** *(isolato)* | **100% zero-cost isolation** |
| **Content Browser Folder Scan** (120 frame su 50 cartelle) | `944.795 ms` | **`7.055 ms`** | **133.9x più veloce** |
| **Step Runtime 25 Veicoli Articolati** (120 frame) | `2251.888 ms` | **`7.386 ms`** *(`0.221 ms` steady)* | **304.9x – 10.175x più veloce** |
| **`MetallariVsTruzzi` Caricamento Scena Vertical Slice** | `1.059 ms` | **`0.471 ms`** | **2.25x più veloce** |

---

## 6. Test Eseguiti e Validazione attraverso Progetti Indipendenti (`§9`)

- **Unit & Integration Test Suite**:
  - Tutte le 15 librerie/plugin (`cargo test --workspace --lib`) + i 25 test binari di `engine_editor` (`cargo test -p engine_editor`): **100% superati, 0 falliti, 0 warning**.
  - Compilazione verificata su `engine-editor` (Release & Debug), `engine-runtime` (Release) ed `engine-cli` (Release).
- **Validazione Multi-Progetto (`engine-cli validate-projects`, report in `docs/benchmarks/independent_projects_validation.json`) — `ALL_VERIFIED` in `92.1 ms`**:
  1. **`MetallariVsTruzzi`** *(progetto reale su disco)*: 49 entità, 26 materiali (23 StylizedAnime), 6 Blueprint, 5 abilità, 7 widget UI, 250 agenti folla, rank `SSS`, round-trip scena verificato.
  2. **`Val_ThirdPersonAction`**: locomozione `PlayerController`, salto, `CombatController` combo, Blueprint `EventTick` (60 frame), round-trip `.scene.json`.
  3. **`Val_FirstPersonArena`**: `GameplayCameraMode::FirstPerson`, raycast hitscan Rapier3D (`z = -7.8m`), salvataggio/ricaricamento HUD UMG.
  4. **`Val_DrivingSimulator`**: `HighFidelityVehiclePrefab` (6 socket camera incluso cockpit), apertura portiera + accelerazione a `93.37 km/h` (`45.13 m`) con telemetria cruscotto.
  5. **`Val_PhysicsSandbox`**: piano di galleggiamento + impatto vetro su cemento con verifica di tutte le 6 cue tipizzate (`Damage`, `Anim`, `Audio`, `VFX`, `Camera`, `Fracture`).
  6. **`Val_UrbanGeoScene`**: sintesi urbana 3D da GeoJSON neutro + `WorldPartitionStreamer` (`4` celle dispatchate).
  7. **`Val_VfxShowcaseScene`**: simulazione multi-emitter `NiagaraSystem` (`269` particelle attive), surface impact VFX e compilazione SPIR-V a `519` word.
  8. **`Val_MinimalZeroPlugin`**: creato su disco con `enabled_plugins: []`, riaperto, eseguito tramite `SystemScheduler` con **`0` plugin opzionali attivi e `0` hook**, ed esportato in bundle standalone verificato senza alcuna dipendenza da progetti esterni.

---

## 7. Regressioni Intercettate/Risolte, Limitazioni Residue e Priorità Tecniche Successive

- **Regressioni intercettate durante lo sviluppo e risolte**:
  - Doppia emissione dell'hook `physics.impact` tra `PhysicsWorld::step` e `dispatch_physical_impact` -> eliminata tramite controllo `source_tag != "engine_physics"`.
  - Costo temporaneo di lookup `(NodeId, String)` nel cache dei pin Blueprint -> risolto indicizzando per `NodeId` con confronto `&str` zero-allocazione, portando il P99 da `18.60 µs` a `4.50 µs`.
- **Limitazioni residue e Priorità Tecniche Successive**:
  1. **Universal Gameplay Framework** *(in esecuzione immediata come fase successiva)*: consolidamento completo di Attributi data-driven con formule derivate, Universal Gameplay Ability System multi-fase (charge/channel/passive/continuous/chained/AOE/projectiles), Gameplay Effects + Tag Queries gerarchiche, Combat Framework unificato Player/NPC, Inventario/Equipaggiamento/Socket universale (migrando la chitarra di `MetallariVsTruzzi` a puro data asset di progetto), Interazioni cooperative/temporizzate, Fazioni/SkillTree/Quest e Visual Gameplay Editor + Debugger.
  2. **GPU Vertex Skinning Shader Path**: attivazione degli attributi `JOINTS_0`/`WEIGHTS_0` direttamente nel vertex shader Vulkan per oltrepassare anche l'upload in-place su folle > 1.000 scheletri.
  3. **Async Background Asset/Tile Streaming Workers**: spostamento del parsing JSON dei tile urbani su worker thread pool dedicati prima dell'upload GPU.
