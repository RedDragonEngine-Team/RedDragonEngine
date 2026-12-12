# MANDATO 49 — Guida alla Migrazione (WS09)

1. **Input**: migrare da letture dirette o InputRouter a engine_core::dragon_input::DragonInput con InputContextKind::{Gameplay, Vehicle, Ui, Dialogue, Pause, Editor, Debug}.
2. **Lifecycle**: utilizzare engine_core::lifecycle::EngineTickController (ixed_dt = 1/60, max_catchup_steps = 4) per disaccoppiare fisica e gameplay dagli FPS.
3. **Physics**: utilizzare engine_physics::dragon_physics::{DragonPhysicsWorld, DragonCharacterController}.
4. **UI**: utilizzare engine_ui::dragon_ui::DragonUiRuntime e verificare locks_gameplay_input() per spingere/rimuovere InputContextKind::Ui su DragonInput.
5. **Save Game**: utilizzare ActionRpgSession::save_atomic / load_atomic con schema_version >= 1.
