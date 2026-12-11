# DragonBlueprint Guide (WS02–WS05)

## Overview
DragonBlueprint combines:
- **Common Visual Graph Model** (`crates/engine_scripting/src/visual_graph.rs`): domain-agnostic graph authoring (`VisualGraphDocument`) with typed pins, strict connection validation, cycle detection (enforced on DAG domains like Audio/BT/SkillTree), groups, comment boxes, copy/paste, undo/redo, layered auto-layout, and 2D spatial grid culling for 10,000+ nodes.
- **Unified Runtime & Register VM** (`crates/engine_scripting/src/blueprint_suite.rs`, `vm.rs`, `runtime.rs`, `sandbox.rs`): `BlueprintExecutionEngine` compiles graphs through `BlueprintCompileCache` (blake3) into `BlueprintVm` for pure compute graphs and routes host/ECS/world graphs through `BlueprintGraph::execute_event` with `ScriptTrustLevel`, `ExecutionBudget`, and `GraphDebuggerState` breakpoints.
- **25-Family Node Library**: `BlueprintNodeRegistry::with_standard_library()` documents and validates nodes across Math, Logic, String, Collections, Time, Transform, Entity, ECS, Input, Audio, Camera, UI, Gameplay, Combat, Abilities, Inventory, Equipment, Interaction, Quest, Dialogue, AI, Save, Cinematics, AssetLoading, and Debug.

## 12 Executable Examples
Constructible via `engine_scripting::blueprint_suite::all_12_executable_examples()`:
1. Automatic Door (`ex_01_door`)
2. Multi-Floor Elevator (`ex_02_elevator`)
3. Item Dispenser (`ex_03_dispenser`)
4. Interactive NPC (`ex_04_npc`)
5. Pressure Plate Trap (`ex_05_trap`)
6. Quest Zone Trigger (`ex_06_quest_trigger`)
7. Audio Activation Trigger (`ex_07_audio_cue`)
8. UI HUD Controller (`ex_08_ui_control`)
9. Cooldown Ability Cast (`ex_09_ability_cd`)
10. Cinematic Camera Cut (`ex_10_camera_cut`)
11. Cinematic Sequence Trigger (`ex_11_cinematic_seq`)
12. Dual Switch Vault System (`ex_12_switch_system`)

## Verification
```powershell
$env:CARGO_TARGET_DIR = "D:\rde-p01-target"
cargo test -p engine_scripting
```
