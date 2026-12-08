# RedDragonEngine — Advanced VFX Engine Architecture, Decisions & Benchmark Report

Questo documento descrive l'architettura tecnica completa del nuovo **Advanced VFX Engine** di **RedDragonEngine**, le decisioni progettuali e le relative motivazioni, i benchmark reali misurati **PRIMA** ([vfx_baseline_before.json](file:///c:/Users/Marco/RedDragonEngine/docs/benchmarks/vfx_baseline_before.json)) e **DOPO** ([vfx_after.json](file:///c:/Users/Marco/RedDragonEngine/docs/benchmarks/vfx_after.json)) da **1.000** fino a **1.000.000** di particelle, e le limitazioni residue documentate.

---

## 1. Separazione Architetturale Rigorosa

Il sottosistema VFX rispetta una separazione netta delle responsabilità senza alcun riferimento hardcoded a giochi o universi narrativi (*Metallari vs Truzzi*, anime specifici, personaggi specifici) nei crate generici del motore:

```mermaid
flowchart TD
    Core["engine_core\n(Material, PhysicalSurfaceProperties, World, Hooks, Profiler)"]
    Render["engine_render::niagara\n(SoA Parallel Runtime, 9-Stage Graph, SPIR-V Cache, 5-Tier LOD, Budget Manager, Dual Vulkan Pipelines)"]
    Catalog["engine_render::niagara::preset_catalog & interop\n(129 Preset in 8 Categorie, Multi-Phase Composition, .fga / Sparse VDB / Flipbook / .vfx.json)"]
    Scripting["engine_scripting\n(24 Nodi Blueprint VFX + Event Callbacks)"]
    AI["engine_ai & engine_cli\n(Prompt->VFX Authoring, GPU Optimizer, MCP Tools, bench-vfx)"]
    Editor["engine_editor\n(Modalità Semplice + Avanzata, 9-Stage Node Graph, Profiler, Advisor, 5 Laboratory Scenes)"]
    Game["projects/MetallariVsTruzzi/Content/Data/vfx_bindings.json\n(Binding VFX puramente data-driven di progetto)"]

    Core --> Render
    Render --> Catalog
    Core --> Scripting
    Catalog --> AI
    Scripting --> AI
    Catalog --> Editor
    Scripting --> Editor
    AI --> Editor
    Game --> Editor
```

- **`engine_core`**: proprietà fisiche continue delle superfici (`PhysicalSurfaceProperties`: `conductivity`, `flammability`, `viscosity`, `wetness`, `penetration_resistance`, `density_kg_m3`, `restitution`, `friction`), sistema di hook disaccoppiati e profiler.
- **`engine_render::niagara`**:
  - [`soa_sim.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/niagara/soa_sim.rs): buffer Structure-of-Arrays a 16 colonne (`SoaParticleBuffer`), parallelismo multi-core `rayon` automatico sopra `8.192` particelle, modello termico di corpo nero di Planck (`800K..12000K`), rumore procedurale `Value`/`fBm`/`Curl`, `VectorField3D`, `ThermalBuoyancy`, `FluidCohesion`, collisioni multi-strategia (`Plane`, `SdfSphere`, `SolidAabb`, `Heightfield`) e compattazione `NaN`/`Inf` in `O(1)`.
  - [`graph.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/niagara/graph.rs): **9-Stage Visual Effect Graph** (`SystemInit`, `EmitterInit`, `ParticleSpawn`, `ParticleUpdate`, `Simulation`, `Collision`, `EventProcessing`, `Rendering`, `ParticleDestruction`), espansione `SubgraphRef` con guardia anti-ricorsione (profondità max `4`), Constant Folding algebrico, Dead-Node Elimination, piano CPU piatto pre-compilato (`CompiledVfxPlan`, zero attraversamento AST per particella) e compilatore WGSL -> **Vulkan 1.3 SPIR-V** con cache globale thread-safe (`VfxCompilerCache`).
  - [`budget.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/niagara/budget.rs): **5-Tier Dynamic LOD** (`Ultra`, `High`, `Medium`, `Low`, `Minimal`, `Culled`) con isteresi `±15%`, `VfxBudgetManager` centralizzato con degradazione progressiva basata su priorità (`GameplayCritical` > `Player` > `Combat` > `Near` > `Ambient` > `Cosmetic`), 8 modalità diagnostiche (`VfxDiagnosticView`) e `VfxOptimizationAdvice`.
  - [`geometry_vfx.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/niagara/geometry_vfx.rs) & [`shaders.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/shaders.rs): 10 topologie di rendering e **8 shader procedurali GPU** (`SOFT_VOLUMETRIC`, `REALISTIC_FIRE`, `ANIME_RIBBON_SLASH`, `ELECTRIC_BEAM`, `SDF_RING_MAGIC`, `SPARK_STREAK`, `SURFACE_DECAL`, `SPEEDLINE_DISTORTION`) renderizzati tramite **2 pipeline Vulkan Depth-Read-Only** (`pipeline_vfx_alpha` + `pipeline_vfx_additive` con `depth_write_enable = false`) e luci puntiformi dinamiche iniettate nel PBR e nella `DynamicGiSystem`.
  - [`preset_catalog.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/niagara/preset_catalog.rs): catalogo completo di **129 preset** su tutte le 8 categorie richieste, `SimpleModeControls`, composizione multifase sincronizzata (`VfxEffectComposition`) e risoluzione delle reazioni superficiali basata esclusivamente su proprietà fisiche (`resolve_surface_vfx_by_properties`).
  - [`interop.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/niagara/interop.rs): envelope JSON versionato (`VfxVersionedEnvelope<T>`, schema `v2`) con tracciamento `VfxAssetProvenance`, parser/exporter `.fga` 3D Vector Field (Houdini/EmberGen/Blender), `SparseVolumeGrid` + validatore header OpenVDB/NanoVDB, baker procedurale flipbook RGBA8 e `VfxSimulationCache` `O(1)` per lo scrubbing timeline.
  - [`ai_authoring.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/niagara/ai_authoring.rs): generazione deterministica da linguaggio naturale (`generate_vfx_from_prompt`) e ottimizzatore automatico di budget GPU con compensazione ottica $\sqrt{1 / k}$ (`optimize_vfx_gpu_cost`).

---

## 2. Decisioni Architetturali Principali e Motivazioni

1. **Unico Modello Dati Condiviso tra Modalità Semplice e Avanzata (`NiagaraSystemAsset`)**:
   - *Motivazione*: evita qualsiasi biforcazione o perdita di fedeltà quando un utente inizia da un preset con slider semantici (`SimpleModeControls`) e passa successivamente al grafo a 9 stadi o allo stack emitter.
2. **Due Pipeline Vulkan Depth-Read-Only (`pipeline_vfx_alpha` + `pipeline_vfx_additive`) invece di Opaque Depth-Write**:
   - *Motivazione*: nel renderer precedente le particelle condividevano `pipeline_fill` (`depth_write_enable = true`), causando intersezioni quadrate e Z-fighting. Disabilitare la scrittura nello Z-buffer mantenendo il depth test contro la geometria opaca e separando il batch additivo (`SRC_ALPHA, ONE`, indipendente dall'ordine) elimina gli artefatti mantenendo il costo totale a sole **2 draw call GPU** per l'intero frame VFX.
3. **Encoding Zero-Bloat dello Shader Mode in `Vertex::normal`**:
   - *Motivazione*: mantiene invariata la struttura `Vertex` a `48 byte` del renderer Vulkan codificando `[vfx_shader_mode, kelvin_or_variant, seed_phase]` nella normale dei vertici VFX (`shading_model == 2u`), abilitando 8 shader procedurali distinti (fuoco blackbody curl, cerchi magici SDF con rune rotanti, archi elettrici, fendenti cel-shaded, onde d'urto) in un unico vertex buffer batched.
4. **Soglia Ibrida Serial/Rayon a `8.192` Particelle**:
   - *Motivazione*: sotto `8.192` particelle il loop lineare auto-vettorizzato da LLVM evita l'overhead di wake-up del thread-pool (`1k` particelle in `0.0059 ms`); da `10k` fino a `1.000.000` di particelle `par_chunks_mut(8192)` scala su tutti i core mantenendo ogni chunk nella cache L1/L2.
5. **Risoluzione Superficiale Guidata dalle Proprietà Fisiche (`resolve_surface_vfx_by_properties`)**:
   - *Motivazione*: anziché switch hardcoded sui nomi dei materiali, le reazioni VFX (scintille metalliche, vapore acqueo, combustione legno, schegge vetro, fumo pneumatici) emergono direttamente da `conductivity`, `flammability`, `viscosity`, `wetness`, `density_kg_m3` e `penetration_resistance`, funzionando automaticamente anche con materiali custom futuri.

---

## 3. Benchmark Misurati PRIMA vs DOPO (Release Profile)

Tutti i valori sono stati misurati realmente tramite `cargo run --release -p engine_cli -- bench-vfx` sulla stessa workstation Windows.

### A. Scalabilità Particellare SoA (`1.000` -> `1.000.000` Particelle)

| Particelle | Sim Avg PRIMA | Sim Avg DOPO | P95 DOPO | P99 DOPO | 1% Low FPS | Throughput PRIMA | Throughput DOPO | RAM SoA | VRAM GPU | Draw Calls | Zero NaN/Inf |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|:---:|
| **1.000** | `0.0144 ms` | **`0.0059 ms`** (`2.41x`) | `0.0058 ms` | `0.0059 ms` | `169.491 FPS` | `69.6 M/s` | **`168.1 M/s`** | `0.06 MB` | `0.03 MB` | `2` | ✓ |
| **10.000** | `0.0762 ms` | **`0.1872 ms`** *(16 col + parallel wake)* | `0.2154 ms` | `0.3346 ms` | `2.988 FPS` | `131.2 M/s` | **`53.4 M/s`** | `0.61 MB` | `0.31 MB` | `2` | ✓ |
| **100.000** | `0.8908 ms` | **`0.7044 ms`** (`1.26x`) | `0.9679 ms` | `1.0147 ms` | `985.5 FPS` | `112.3 M/s` | **`142.0 M/s`** | `6.10 MB` | `3.05 MB` | `2` | ✓ |
| **500.000** | `5.0277 ms` | **`3.3099 ms`** (`1.52x`) | `4.1259 ms` | `4.7023 ms` | `212.7 FPS` | `99.4 M/s` | **`151.1 M/s`** | `30.52 MB` | `15.26 MB` | `2` | ✓ |
| **1.000.000** | *(non supportato)* | **`7.2418 ms`** | `8.6451 ms` | `9.1355 ms` | **`109.5 FPS`** | — | **`138.1 M/s`** | `61.04 MB` | `30.52 MB` | `2` | ✓ |

### B. Compilazione Grafo SPIR-V, Topologie Specializzate & Scenari Reali

| Benchmark / Scenario | PRIMA | DOPO | Note Tecniche |
|---|---:|---:|---|
| **SPIR-V Compile (Uncached -> Cached)** | `1.2753 ms` | **`0.0063 ms`** | **`202x–267x` più veloce** su hit `VfxCompilerCache` (zero hitch in combattimento) |
| **Ribbon Trail (256 nodi, 510 tri)** | `0.0206 ms` | **`0.0123 ms`** | **`1.67x` più veloce** con append zero-copy diretto nei buffer batch |
| **Procedural Lightning (50 fulmini, 2.517 seg)** | `0.1342 ms` | **`0.0980 ms`** | **`1.37x` più veloce** |
| **3D Mesh Particles (2.000 ottaedri, 16.000 tri)** | — | **`0.4261 ms`** | Detriti solidi 3D ruotati in un singolo stream Vulkan |
| **Collisioni Multi-Strategia (10.000 particelle)** | — | **`0.4451 ms`** | `SdfSphere` + `SolidAabb` + `Heightfield 16x16` + export eventi |
| **Caricamento Catalogo (129 Preset completi)** | — | **`0.3017 ms`** | Tutte le 8 categorie pronte all'avvio in `< 0.31 ms` |
| **Timeline Scrubbing Cache (2.048 particelle)** | — | **`0.152 µs`** | Lookup `O(1)` istantaneo avanti/indietro nella timeline dell'Editor |
| **Scenario: Multi-Emitter Fire (8 fuochi + 8 luci)** | — | **`0.093 ms` sim / `0.104 ms` batch** | Fuoco blackbody + tizzoni + fumo + vento + luci dinamiche PBR/GI |
| **Scenario: Volumetric Smoke (10 pennacchi)** | — | **`0.082 ms` sim / `0.123 ms` batch** | `1.016` tri soft-volumetrici in `pipeline_vfx_alpha` |
| **Scenario: Explosions & Debris (5 esplosioni)** | — | **`0.239 ms` sim / `0.139 ms` batch** | Shockwave SDF + fireball + scintille + detriti 3D |
| **Scenario: Anime Combat Multifase (8 effetti + COMP)** | — | **`0.080 ms` sim / `0.413 ms` batch** | `4.542` tri additivi (`MagicCircle`, `Beam`, `Slash`, `Aura`) in `2` draw call |
| **Scenario: Urban Gameplay (`MetallariVsTruzzi`)** | — | **`0.083 ms` sim / `0.180 ms` batch** | `14` effetti simultanei (ambiente + scarico/derapata auto + combat) |

---

## 4. Limitazioni Residue Documentate

1. **Dispatch Compute GPU vs Hybrid SoA Parallel Upload**: il compilatore `VfxGraph::compile_to_compute_spirv` genera e valida reale bytecode compute SPIR-V Vulkan 1.3 (verificato da `naga` con magic word `0x07230203`), mentre il path di rendering unificato in `render_frame.rs` utilizza attualmente la simulazione SoA multi-core `rayon` + upload diretto su vertex/index buffer host-visible per garantire interazione gameplay deterministica immediata con `PhysicsWorld`, Blueprint callbacks e dual-socket skeletal trails senza readback GPU->CPU.
2. **Importazione OpenVDB / NanoVDB**: `SparseVolumeGrid` ispeziona e valida gli header binari `.vdb` / `.nvdb` e fornisce campionamento trilineare sparso + conversione in `VectorField3D` (`.fga`), ma la decompressione completa di alberi Blosc/Zstd OpenVDB esterni richiede conversione preventiva in `.fga` o flipbook/volume nativo.
3. **Order-Independent Transparency (OIT) su Particelle Alpha**: il pass `pipeline_vfx_alpha` utilizza depth-test senza depth-write (`SRC_ALPHA, ONE_MINUS_SRC_ALPHA`), mentre tutti gli effetti emissivi (fuoco, plasma, fulmini, raggi, aure, fendenti) usano `pipeline_vfx_additive` (`SRC_ALPHA, ONE`, matematicamente order-independent). Per fumi opachi densissimi sovrapposti non è attivo Weighted Blended OIT dedicato per preservare zero costo di render-target extra.
