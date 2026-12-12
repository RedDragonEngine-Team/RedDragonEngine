# MANDATO 49 — Codice Legacy e Compatibilità (WS07, WS09)

In conformità con i vincoli del Mandato 49, nessun modulo esistente utilizzato da esempi o test è stato eliminato distruttivamente:
- I moduli legacy (engine_audio::MetaSoundGraph, engine_world::navmesh::NavGrid, engine_gameplay::collision::CharacterCollider) sono mantenuti come COMPATIBILITY_LAYER mentre i nuovi consumer e ActionRpgSession utilizzano esclusivamente i sistemi canonici (DragonInput, EngineTickController, DragonUiRuntime, DragonPhysicsWorld, DragonCharacterController).
