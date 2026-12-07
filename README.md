# Engine — AI-Native, Modular Rust + Vulkan 1.3 Game Engine (Windows)

Un game engine progettato da zero in **Rust**, esclusivamente per **Windows + Vulkan 1.3**, modulare, veloce, senza dipendenze incrociate e nativamente orientato all'**AI (MCP, CLI, Multi-Agent Realtime Bridge, WordPress-style Hooks)**.

## Architettura Workspace

| Crate / Plugin | Responsabilità |
| --- | --- |
| `crates/engine_core` | Kernel disaccoppiato: **WordPress-style Hooks** (`add_action`, `do_action`, `add_filter`, `apply_filters`), EventBus, World ECS/Scene, **Materiali Fisici & Funzionali** oltre PBR (metallo, legno, plastica, ferro, carta, terra, fluidi, roccia, vetro, carne, gomma), Plugin Manager, **Persistenza dei Livelli**, Profiler, Logger strutturato |
| `crates/engine_render` | **Vulkan 1.3 puro** (`ash` + `naga` WGSL→SPIR-V senza dipendenze C SDK): Viewport Unreal-style (`Lit`, `Unlit`, `Wireframe`, `LightingOnly`, `Normals`, `Depth`), **Illuminazione Globale Dinamica (GI)**, stile unificato **PS1 ↔ PS5/PC** senza multi-backend, **Niagara-style VFX** |
| `crates/engine_physics` | Fisica 3D avanzata (`rapier3d`): gravità, impatti, forze, impulsi, velocità, massa, attrito, raycast, hook `physics.impact` |
| `crates/engine_animation` | Animazioni & Rigging stile Unreal: Scheletri, Clip, Skinning, **Animation State Machine** con cross-fade e AnimNotify hooks |
| `crates/engine_audio` | Audio modulare stile **MetaSound**: Oscillatori, Noise, ADSR, Low-Pass, Spatial 3D, WAV, suoni d'impatto procedurali per materiale fisico |
| `crates/engine_ui` | Sistema **UI / Widget stile UMG**: HUD, ProgressBar, Slot, Text, Forme (`Circle`, `Rectangle`, `RoundedRect`, `Line`, `Polygon`), Panel, Window, Modal, Button |
| `crates/engine_scripting` | **Visual Scripting stile Unreal Blueprint**: nodi Event/Flow/Math/World/Hook serializzabili in JSON (usabili da UI e agenti AI) |
| `crates/engine_gameplay` | **Dialoghi**, **Missioni/Quest & Eventi Dinamici**, **Camere Avanzate** & **Cutscene/Timeline Sequencer** |
| `crates/engine_world` | **Level Blockout** (scale, estrusioni, **Bevel/smussare**, **Round/arrotondare**), **Terrain System** (pennelli Raise/Lower/Extrude/Flatten/Smooth + Foliage alberi/erba), **Generazione 3D da Coordinate/JSON/GeoJSON (Palermo) e LiDAR**, **LOD, Chunk Streaming, Frustum Culling** |
| `crates/engine_assets` | Importer multi-formato: **glTF/GLB**, **OBJ/MTL**, **FBX** (Mixamo/Blender/SketchUp), **STL**, Texture con Mipmap automatiche |
| `crates/engine_ai` | **Server MCP (JSON-RPC 2.0)** stdio + **Bridge TCP Realtime (`127.0.0.1:7777`)** con **Multi-Agent Coordinator** per far lavorare più agenti AI in tempo reale davanti ai tuoi occhi |
| `crates/engine_editor` | Editor Windows nativo Vulkan + egui stile Unreal Engine |
| `crates/engine_cli` | CLI (`engine-cli`) e server MCP stdio (`engine-cli mcp-stdio`) |
| `plugins/plugin_prerendered_bg` | Plugin ufficiale per **fondali prerenderizzati stile Resident Evil (GameCube)** con camere fisse e depth mask |
| `plugins/plugin_survival_horror` | Plugin di esempio genere Survival Horror (inventario a slot, sanità, persistenza oggetti via hook) |

## Avvio Rapido (Windows)

```powershell
# Compila tutto il workspace ed esegui i test
cargo test --workspace

# Avvia l'Editor Vulkan 1.3 (con Bridge MCP Live su 127.0.0.1:7777)
cargo run --release -p engine_editor

# In un altro terminale (o da un agente AI via MCP), controlla l'Editor in tempo reale:
cargo run -p engine_cli -- spawn Torre_Palermo --mesh cube --material rock --x 4 --y 2 --z -2
cargo run -p engine_cli -- view-mode Wireframe
cargo run -p engine_cli -- preset ps1
cargo run -p engine_cli -- import-geojson
cargo run -p engine_cli -- mcp-stdio
```
