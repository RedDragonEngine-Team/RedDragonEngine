# MANDATO 49 — Remaining Limitations

1. **Wiring diretto di ActionRpgSession dentro il loop 3D di crates/engine_runtime/src/main.rs**: il modulo ActionRpgSession è completo e testato in engine_gameplay, mentre engine_runtime/src/main.rs mantiene ancora il loop Survival Horror come default fino alla sostituzione completa del dispatcher di modalità di gioco.
2. **Prefab Visual Override UI in Dragon Editor**: lo schema engine_core::prefab è completo, ma la creazione/propagazione visuale degli override nell'Inspector richiede un pannello dedicato.
3. **Soak 60 minuti + sessione interattiva GUI registrata (WS69/WS71)**: la validazione interattiva umana su Dragon Editor e il soak continuo da 60 minuti sulla demo standalone restano da completare in una sessione dedicata.
