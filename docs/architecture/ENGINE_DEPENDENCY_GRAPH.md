# RedDragonEngine — Engine Dependency Graph

Verified across all 16 workspace crates (`14` engine crates + `2` optional plugins) and enforced automatically by `engine_core::tests_architecture`.

```mermaid
flowchart TD
    CORE["engine_core (ECS, AssetRegistry, Math, Profiler, Capabilities)"]
    PHYS["engine_physics (Rapier3D, Colliders, Destruction)"]
    ANIM["engine_animation (Skeleton, IK, BlendSpace, LOD)"]
    AUDIO["engine_audio (LiveAudioMixer RT Callback, Submixes)"]
    UI["engine_ui (Retained UiTree, Layout, Paint, Headless, Typography)"]
    ASSETS["engine_assets (Importers, DDC, Cooked Formats)"]
    GAME["engine_gameplay (GameSession, Combat, GAS, Vehicles, Builders)"]
    WORLD["engine_world (World Partition, Streaming, NavMesh, Urban)"]
    SCRIPT["engine_scripting (Blueprint VM, Safe PureMemoTable)"]
    RENDER["engine_render (Vulkan 1.3 Multi-FIF, GPU-Driven Indirect, UI Pipeline)"]
    AI["engine_ai (MCP Server, Diagnostics, Memory/UI Tools)"]

    P_BG["plugin_prerendered_bg (optional)"]
    P_SH["plugin_survival_horror (optional)"]

    RT["engine_runtime (Standalone Binary — 13.89 MB plugin-free)"]
    ED["engine_editor (Authoring, PIE, UI Designer, Inspector)"]
    CLI["engine_cli (Benchmarks, Cooking, Packaging)"]

    CORE --> PHYS
    CORE --> ANIM
    CORE --> AUDIO
    CORE --> UI
    CORE --> ASSETS
    CORE --> WORLD
    CORE --> RENDER
    CORE --> GAME
    GAME --> SCRIPT
    CORE --> SCRIPT

    RENDER --> RT
    GAME --> RT
    UI --> RT
    WORLD --> RT
    SCRIPT --> RT

    RENDER --> ED
    GAME --> ED
    UI --> ED
    AI --> ED
    P_BG -. optional .-> ED
    P_SH -. optional .-> ED
    P_BG -. optional .-> RT
    P_SH -. optional .-> RT
    P_BG -. optional .-> CLI
    P_SH -. optional .-> CLI
```

## Enforced Layer Invariants
- `engine_core` has **zero** dependencies on higher engine layers (`engine_render`, `engine_physics`, `engine_gameplay`, `engine_ui`, `engine_editor`, `engine_runtime`).
- `engine_ui` has **zero** dependencies on `engine_gameplay`, `engine_render`, `engine_editor`, plugins, or browser runtimes (`cef`, `electron`, `webkit`).
- `engine_runtime` has **zero** dependency on `engine_editor`.
- All plugins (`plugin_prerendered_bg`, `plugin_survival_horror`) are strictly `optional = true` behind Cargo features.
