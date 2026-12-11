# RedDragonEngine — AI-Native, Modular Rust + Vulkan 1.3 Game Engine (Windows)

**RedDragonEngine** è un game engine general-purpose progettato da zero in **Pure Rust**, esclusivamente per **Windows + Vulkan 1.3**, modulare, data-driven, ad alte prestazioni e nativamente orientato all'**AI (MCP JSON-RPC 2.0, CLI, Multi-Agent Realtime Bridge, WordPress-style Hooks)**.

Per trovare, installare e condividere il progetto privato **Metallari vs Truzzi**, consulta la [guida al repository del gioco](docs/METALLARI_VS_TRUZZI_GITHUB.md).

---

## Architettura del Workspace

| Crate / Plugin | Responsabilità |
| :--- | :--- |
| `crates/engine_core` | Kernel disaccoppiato: **WordPress-style Hooks** (`add_action`, `do_action`, `add_filter`, `apply_filters`), EventBus, World ECS/Scene, **Unified Reactive Materials** (`UnifiedMaterialAsset`, proprietà PBR/SI/acustiche/termiche, `SurfaceDynamicState` meteo-reattivo, `DamageEvent`, `EnvironmentSample`), Asset Registry con handle generazionali & LRU, Profiler P50/P95/P99, Plugin Manager, Persistenza |
| `crates/engine_render` | **Vulkan 1.3 puro** (`ash` + `naga` WGSL→SPIR-V, `gpu-allocator`, persistent `VkPipelineCache`, GPU hardware timestamps): Viewport Unreal-style (`Lit`, `Unlit`, `Wireframe`, `LightingOnly`, `Normals`, `Depth`), GI Dinamica, state-sorting draw calls, **Niagara-style SoA VFX Engine** |
| `crates/engine_physics` | Fisica 3D (`rapier3d`) + **Advanced Collision Foundation** (Local Coordinate Frame 50 km, query BVH lazy `raycast`/`sphere_cast`/`box_cast`/`overlap_box`, `.ecol` DDC baking) + **Destruction & Deformation Engine** (27 materiali SI, frattura Voronoi conservativa di massa/impulso, deformazioni elastiche/plastiche, `StructuralGraph` con cedimenti a catena, dinamica veicoli) |
| `crates/engine_animation` | **Animation, Rigging & AI Motion Engine**: Dual Quaternion Skinning (DQS), Morph Targets, Retargeting semantico (Mixamo/Unreal/Unity/Blender), BVH I/O, Two-Bone Analytic IK & N-Bone FABRIK sub-millimetrico, Look-At, Blend Spaces, Motion Matching, ARKit/FACS Facial + Lip Sync, ABP |
| `crates/engine_audio` | **MetaSound & Spatial Acoustic Engine** (WASAPI via `cpal`): DAG DSP 26 nodi, mixer gerarchico, 13 preset acustici (`RT60`/LPF), `AcousticRoom` & `AcousticPortal` dinamici, Doppler, audio materiale-dipendente, **Voice Virtualizer** per migliaia di sorgenti logiche |
| `crates/engine_ui` | **Native UMG-style UI & Widget Framework**: Layout Flex/Grid con dirty cache, Style/Theme switching, `VirtualTable` 100k righe, `LiveChart` con downsampling, drag & drop, animazioni con reduced motion, RON/JSON prefabs |
| `crates/engine_scripting` | **Visual Scripting stile Unreal Blueprint**: EventGraph, Functions, Macros, variabili, compiler, serializzazione JSON (usabile da Editor e agenti AI) |
| `crates/engine_gameplay` | **Advanced Camera, Cinematic, Director & Sequencer Engine** (ottica fisica Full Frame/Super35/IMAX, preset 14–135mm & Anamorfico, EV100/DoF/Dolly-Zoom, spline arc-length, `SpringArmRig`, `CameraStack` con blend interrompibile, `AutoDirector` Rule of Thirds & regola dei 180°, `CinematicSequence` con Cutscene Skip sicuro, `ReplayRecorder`, `PhotoMode`), Dialoghi, Quest, Enemy AI |
| `crates/engine_world` | **Environment & Weather Engine** (11 preset meteo, `WeatherVolume`, `IndoorShelterVolume` con breach dinamico, `AstronomicalClock` Sole/Luna/Rayleigh/Mie, fulmini + ritardo tuono fisico, `WindField` 3D con vortici, griglia accumulo pioggia/neve/ghiaccio), World Partition Streaming, Parametric Geometry, Terrain, NavMesh A*, GeoJSON/LiDAR |
| `crates/engine_assets` | Asset Pipeline & **Derived Data Cache (DDC)**: importer glTF/GLB, OBJ/MTL, FBX, STL; ottimizzazione mesh (`meshopt`, QEM LOD), compressione texture **BC1/BC5 `.etex`** con mipmap, asset cooking `.emesh` |
| `crates/engine_ai` | **Server MCP (JSON-RPC 2.0)** stdio + **Bridge TCP/HTTP Realtime (`127.0.0.1:7777`)** + **Multi-Agent Coordinator** |
| `crates/engine_editor` | Editor Windows nativo Vulkan 1.3 + egui (Level Viewport, Blueprint Editor, UMG Widget Designer, Material Editor, Content Browser) |
| `crates/engine_cli` | CLI (`engine-cli`), server MCP stdio, asset cooker e suite completa di benchmark Release |
| `plugins/plugin_prerendered_bg` | Plugin per fondali prerenderizzati con camere fisse e maschere di profondità |
| `plugins/plugin_survival_horror` | Plugin Survival Horror (inventario a slot, combinazioni, persistenza via hook) |

---

## Benchmark Reali (Release)

Misurazioni eseguite su **Windows 10 Pro x86_64**, **AMD Ryzen 9 9900X (12C/24T)**, **64 GB RAM**, **NVIDIA GeForce RTX 5060 Ti**, `rustc 1.100.1`, profilo `--release`:

| Sottosistema | Comando CLI | Workload | Risultato Misurato |
| :--- | :--- | :--- | :--- |
| **Renderer & DDC** | `engine-cli bench` | Sponza VRAM con `.etex` BC1/BC5 | **281.67 MB → 49.42 MB** (**-82.46%**) |
| **Renderer State Sort** | `engine-cli bench` | 10,000 entità opache | **-99.90%** state binds |
| **UI Framework** | `engine-cli bench-ui` | 10,000 widget (cached) / `VirtualTable` 100k righe / `LiveChart` 100k punti | **0.014 µs** / **0.09 µs/frame** / **-99.49%** vertici |
| **Physics** | `engine-cli bench-physics` | 1,000 corpi rigidi dinamici | **P50 = 1.62 ms** |
| **Collision BVH & LWC** | `engine-cli bench-collision` | 10,000 collider statici (lazy BVH) · errore a 0 m e 50 km | **0.143 ms** (**1,422×** speedup) · **0.000 mm** |
| **Animation & IK** | `engine-cli bench-anim` | 1,000 personaggi (pose / DQS / Two-Bone IK) | **1.175 ms** / **4.013 ms** / **0.0155 ms** |
| **Camera & Sequencer** | `engine-cli bench-camera` | 1,000 camere virtuali · 5,000 keyframe · 100 candidati `AutoDirector` | **0.90 µs** · **3.30 µs** · **3.80 µs** (P50) |
| **Environment & Wind** | `engine-cli bench-env` | 10,000 query 3D meteo + vento + vortici | **0.092 µs / query** (920.40 µs totali) |
| **Reactive Materials** | `engine-cli bench-env` | 100,000 valutazioni `resolve_dynamic` (pioggia/neve/ghiaccio) | **6.4 ns / eval** (638.70 µs totali) |
| **Audio Virtualizer** | `engine-cli bench-env` | 2,000 sorgenti logiche → top 64 voci fisiche | **5.95 µs / frame** |
| **Destruction** | `engine-cli bench-env` | Voronoi 64 shard · Deform 2k vertici · `StructuralGraph` 500 nodi | **5.90 µs** · **11.30 µs** · **121.30 µs** |

---

## Avvio Rapido (Windows)

```powershell
# Verifica qualità (0 warning) e suite di test completa
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Compila in Release e avvia l'Editor Vulkan 1.3 (Bridge MCP Live su 127.0.0.1:7777)
cargo build --release --workspace
.\target\release\engine-editor.exe

# Esegui i benchmark ripetibili in Release
.\target\release\engine-cli.exe bench
.\target\release\engine-cli.exe bench-ui
.\target\release\engine-cli.exe bench-physics
.\target\release\engine-cli.exe bench-collision
.\target\release\engine-cli.exe bench-anim
.\target\release\engine-cli.exe bench-camera
.\target\release\engine-cli.exe bench-env

# Controlla l'Editor live tramite CLI / MCP
.\target\release\engine-cli.exe spawn Torre_Palermo --mesh cube --material rock --x 4 --y 2 --z -2
.\target\release\engine-cli.exe mcp-stdio
```

## Qualità video

Editor e runtime usano lo stesso renderer. Nelle impostazioni di progetto puoi regolare illuminazione, esposizione, bloom, saturazione, nebbia ed effetti visivi. La griglia dei vertici, la quantizzazione del colore e le scanline si regolano separatamente. Impostare un effetto a zero lo disattiva. L'export trasferisce le impostazioni del progetto al gioco standalone.

Il limite software dei fotogrammi è facoltativo. Il valore `0` lascia gli FPS liberi e VSync si può abilitare separatamente. L'effettiva modalità di presentazione dipende da quelle offerte dal driver.

Con l'editor aperto puoi aggiornare un singolo effetto lasciando gli altri valori impostati.

```powershell
.\target\release\engine-cli.exe video-effects --color-levels 32
```

## Cache locale

`RDE_DDC_DIR` sposta il DDC predefinito usato dal runtime e dagli import glTF: bundle, immagini derivate, texture Vulkan, HDRI, shader Raster e cache pipeline. Se non impostata, rimane `Saved/DDC` rispetto alla directory di avvio. Impostarla prima di avviare l'engine; i percorsi espliciti di progetto prevalgono. Per separare anche la compilazione e le catture del laboratorio, impostare rispettivamente `CARGO_TARGET_DIR` e `RED_DRAGON_M36_OUTPUT_ROOT`.

## Skinning Raster

Il percorso Raster può deformare su Vulkan le mesh a quattro influenze con una palette compatta fino a 64 joint per mesh. Nel debugger personaggi (`F8`) si può scegliere Auto, CPU o GPU con fallback e leggere la telemetria della submission. Per la sessione standalone impostare `RDE_SKINNING=auto`, `cpu` o `gpu` prima dell'avvio. Le mesh con morph, le palette non rappresentabili e il percorso RTX usano il fallback CPU. Vedere il [rapporto 36-C](docs/MANDATO_36C_TECHNICAL_REPORT.md) per limiti, fixture e misure.
