# MANDATO 49 — Matrice Obbligatoria delle Duplicazioni (WS00, WS02, §5)

| Responsabilità | Impl. A | Impl. B / Altre | Canonico Scelto | Stato Finale |
|---|---|---|---|---|
| Input | engine_core::input::InputRouter | engine_core::enhanced_input::EnhancedInputSubsystem | engine_core::dragon_input::DragonInput | UNIFIED (facciata canonica con priorità contesti e blocco gameplay) |
| UI Runtime | engine_ui::UiTree | engine_ui::dragon_ui_suite::RetainedUiEngine, UiLayerStack | engine_ui::dragon_ui::DragonUiRuntime | UNIFIED (unico entry point con focus/input-blocking) |
| Physics & Collision | engine_physics::PhysicsWorld (Rapier3D) | engine_gameplay::collision::CharacterCollider (AABB custom) | engine_physics::dragon_physics::DragonPhysicsWorld | CANONICAL (AABB legacy mantenuto solo per compatibilità) |
| Character Controller | engine_physics::character | engine_gameplay::player_controller, character_locomotion | engine_physics::dragon_physics::DragonCharacterController | CANONICAL (fixed-step con coyote time, jump buffer, knockback) |
| Vehicle Physics | engine_physics::vehicle | engine_gameplay::vehicle | engine_physics::vehicle (solver) + engine_gameplay::vehicle_interaction (mount/camera) | SEPARATED BY RESPONSIBILITY |
| Combat | combat, ction_combat, dvanced_combat | unified_combat, ction_rpg_runtime | engine_gameplay::action_rpg_runtime::ActionRpgSession + unified_combat | CANONICAL |
| GAS / Abilities | engine_gameplay::gas | engine_gameplay::universal_gas | universal_gas | COMPATIBILITY_LAYER |
| Dialogue | dialogue::DialogueTree | dialogue_graph::DialogueGraph | dialogue_graph::DialogueGraph | CANONICAL |
| Persistence / Save | engine_core::persistence | save_system, engine_gameplay::persistence | engine_core::persistence + ActionRpgSession::save_atomic | UNIFIED (scrittura atomica .tmp -> rename) |
| Audio Graph | MetaSoundGraph (legacy linear) | metasound::MetaSoundPatch (DAG) | metasound::MetaSoundPatch | LEGACY MARKED |
| NavMesh | engine_world::navmesh::NavGrid | engine_world::tiled_navmesh::TiledNavMesh | TiledNavMesh | LEGACY MARKED |
| Lifecycle / Tick | Loop ad-hoc in runtime/editor | engine_physics::simulation::FixedTimestepClock | engine_core::lifecycle::EngineTickController | CANONICAL |
