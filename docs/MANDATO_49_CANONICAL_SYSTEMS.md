# MANDATO 49 — Architettura Engine Unificata

## Mappa Crate Canonici (Cargo.toml)
| Crate | File .rs | Responsabilità Canonica |
|---|---:|---|
| engine_core | 44 | EngineContext, World/ECS, DragonInput, EngineTickController, EventBus, PrefabLibrary, PersistenceManager |
| engine_physics | 24 | DragonPhysicsWorld (apier3d 0.22), DragonCharacterController, Vehicle, Ragdoll (XPBD), CollisionSystem |
| engine_ui | 27 | DragonUiRuntime (UiTree + RetainedUiEngine + UiLayerStack) |
| engine_gameplay | 55 | ActionRpgSession, GameplayTagRegistry, UnifiedCombat, GAS, Inventory, DialogueGraph, QuestManager, AIFramework |
| engine_animation | 21 | Skeleton, Skinning, UnifiedAnimGraph, ABP, ProceduralIK, RootMotion |
| engine_audio | 21 | MetaSoundPatch (DAG), SpatialAudioEngine, LiveAudioMixer (cpal WASAPI) |
| engine_scripting | 21 | BlueprintGraph, BlueprintExecutionEngine (VM), VisualGraph, DragonScript |
| engine_world | 45 | TiledNavMesh, LandscapeConfig, WorldPartition, UrbanScene, GIS/LiDAR |
| engine_assets | 22 | Importer glTF/GLB/OBJ/FBX/STL, DDC, DragonVault |
| engine_render | 98 | Vulkan 1.3 Hybrid/RTX, DragonGI, ReSTIR DI, SVGF, TSR, XeSS 2.0 |
| engine_editor | 108 | Dragon Editor unificato (Docking, Outliner, Inspector, Viewport, Gizmo, PIE, Visual Scripting, Graphics Studio) |
| engine_runtime | 5 | Player standalone Windows (engine-runtime.exe) |
| engine_ai | 10 | MCP Server JSON-RPC 2.0 / Multi-Agent Coordinator |
| engine_cli | 35 | CLI, showcase, benchmark e tool diagnostici |

