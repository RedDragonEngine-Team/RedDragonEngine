# MANDATO P01 — Engine Architecture & Conflict Boundary Map

Baseline commit: `d73de962b9a97da0c2ffcc2c56e51a1dc5f6e13c` (`origin/main`)
Development branch: `feature/gameplay-creation-suite` (worktree `C:\Users\Marco\RedDragonEngine-Gameplay`)

## 1. Workspace Crate Map & Dependency Topology

```
engine_core (ECS, EventBus, CommandProcessor, EnhancedInput, SaveSystem, Settings, GameplayInfra)
 ├── engine_physics (Rapier3D collision/raycast)
 ├── engine_animation (skeletal skinning, morphs — PROTECTED)
 ├── engine_audio (LiveAudioMixer/cpal, DSP rack, Acoustics, MetaSoundPatch, QuartzClock/Music)
 ├── engine_ui (Retained UiTree, Layout, Binding, Animation, Style/Themes, i18n/a11y, Presets)
 ├── engine_scripting (VisualGraphDocument, BlueprintGraph, BlueprintVm, NodeRegistry, Sandbox/Debugger)
 ├── engine_world (Terrain, TiledNavMesh, Streaming)
 ├── engine_assets (glTF/FBX/Cooked/DragonVault — PROTECTED)
 ├── engine_gameplay (Foundation, GAS, UniversalGAS, Combat, Interaction, Inventory, Progression, Economy, AI, Dialogue, Quest, Cinematics, SaveBridge)
 ├── engine_render (Vulkan, RenderGraph, RTX, Compute Skinning — PROTECTED)
 ├── engine_ai (MCP/Agent tools)
 ├── engine_editor (egui IDE, UnifiedGraph, BlueprintEditor, UiDesigner, MetaSoundView, BTEditor, Modular Panels)
 ├── engine_runtime (Standalone runner — PROTECTED)
 └── engine_cli (Project scaffolding & CLI)
```

## 2. High-Conflict Boundary Policy (Michele Parallel Work)

| Path / Subsystem | Risk | Policy | Integration Strategy |
|---|---|---|---|
| `crates/engine_render/**` | **CRITICAL** | **DO NOT MODIFY** | Use existing `UiDrawCommand`, `Camera`, and trait adapters only |
| `crates/engine_assets/**` | **HIGH** | **DO NOT MODIFY** | Consume public asset IDs / `AssetId` references |
| `crates/engine_animation/**` | **HIGH** | **DO NOT MODIFY** | Trigger animation cues via trait/event adapters |
| `crates/engine_runtime/src/main.rs` | **HIGH** | **DO NOT MODIFY** | Deliver standalone demos as crate examples/projects |
| `examples/dragon_graphics_ultimate/**` | **HIGH** | **DO NOT MODIFY** | Keep P01 demos/benchmarks completely separate |
| `crates/engine_editor/src/{character_debug,dragon_graphics_studio}.rs`, `app/{pie_loop,windows}.rs` | **HIGH** | **DO NOT MODIFY** | Build modular panels in dedicated files; document minimal hook points |
| `crates/engine_core/src/{mesh,material,storage}.rs` | **HIGH** | **DO NOT MODIFY** | Add new gameplay infra in separate modules (`gameplay_infra.rs`) |
| `Cargo.toml` / `Cargo.lock` | **MEDIUM** | **ZERO/MINIMAL** | Reuse existing workspace dependencies (`glam`, `serde`, `uuid`, `cpal`, `hound`, `blake3`, `lz4_flex`, `slotmap`, `ron`, `egui`, `rand`) |

## 3. Canonical Consolidation Stack (Avoiding Duplication)

1. **Common Infra (`engine_core`)**: `EventBus` (typed + lifetime subscriptions + deferred + broadcast + recursion guard), `CommandProcessor`, `gameplay_infra::{DataTable, CurveTable, ObjectPool, CooldownScheduler, EntityRef, RuntimeConfigStore}`, `WorldSavePackage` (`PersistentId`-keyed atomic RON + blake3).
2. **Visual Graph (`engine_scripting::visual_graph`)**: Single headless `VisualGraphDocument` data model + spatial index + undo/redo + validation + auto-layout, with domain-specific compilers for Blueprint, Audio, Dialogue, Quest, Behavior Tree, State Machine, and Skill Tree.
3. **Visual Scripting (`engine_scripting`)**: `BlueprintGraph` + `BlueprintCompileCache` + `BlueprintVm` compiled execution path with fallback host bridge, `GraphDebuggerState`, `ExecutionBudget`, and `BlueprintNodeRegistry`.
4. **UI (`engine_ui`)**: Retained `UiTree` + incremental dirty-flag `UiLayoutCache` + virtualized list/grid + `ReactiveBindingStore` + `UiAnimator` + `ThemeRegistry` + `LocalizationTable` + `AccessibilitySettings` + `UiPresetLibrary`.
5. **Audio (`engine_audio`)**: `LiveAudioMixer` (lock-free RT callback, 64 active + virtualized voices) + `DspRack` + `AcousticWorld` + `MetaSoundPatch` (DAG SoundGraph, deprecating linear `MetaSoundGraph`) + `InteractiveMusicDirector` / `QuartzClock` + `AudioPresetLibrary`.
6. **Gameplay (`engine_gameplay`)**: `foundation` + `gas`/`universal_gas` + `unified_combat`/`advanced_combat` + `interaction` + `items_inventory` + `factions_progression` + `economy` (currencies, shops, seeded loot, crafting) + `templates` (15 genre templates).
7. **AI & Narrative (`engine_gameplay` + `engine_world`)**: `ai_framework` + `enemy_ai` (BT/HSM/Utility/Blackboard/Perception/LOD) + `TiledNavMesh` (`TiledNavAgent` bridge) + `dialogue_graph` (canonical over legacy `dialogue.rs`) + `quest_system` (graph-driven, persistent, duplicate-event safe).
8. **Cinematics & Services (`engine_gameplay` + `engine_core`)**: `cinematic::{director, sequencer, optics, spline_rig}` + `DragonSaveService` (atomic `WorldSavePackage` + `GameplaySaveSnapshot` + corruption recovery) + `DragonSettingsService` (apply/cancel/reset/profiles).
