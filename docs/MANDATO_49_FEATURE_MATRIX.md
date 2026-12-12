# MANDATO 49 — Feature Matrix

| Sistema | Classificazione | Evidenza |
|---|---|---|
| DragonInput | CANONICAL | crates/engine_core/src/dragon_input.rs + unit test |
| EngineTickController | CANONICAL | crates/engine_core/src/lifecycle.rs + unit test |
| DragonUiRuntime | CANONICAL | crates/engine_ui/src/dragon_ui.rs + unit test |
| DragonPhysicsWorld + DragonCharacterController | CANONICAL | crates/engine_physics/src/dragon_physics.rs + unit test |
| ActionRpgSession | CANONICAL | crates/engine_gameplay/src/action_rpg_runtime.rs + playthrough test |
| Dragon Editor | CANONICAL | crates/engine_editor (108 file) |
| Standalone Windows Package | LIVE_INTEGRATED | D:\rde-m49-evidence\MetallariVsTruzzi_Standalone\MetallariVsTruzzi.exe |
| Prefab Visual Override UI | LIVE_PARTIAL | Core schema completo; UI Inspector da completare |
| engine_runtime ActionRPG direct wiring | LIVE_PARTIAL | ActionRpgSession pronto in engine_gameplay; integrazione loop 3D in engine_runtime/src/main.rs da completare |
