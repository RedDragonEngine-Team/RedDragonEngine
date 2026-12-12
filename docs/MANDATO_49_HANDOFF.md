# MANDATO 49 — Handoff

Tutti i checkpoint **M49-A..F** sono consolidati su main con 27 report in docs/MANDATO_49_*.md, zero regressioni M48, suite test workspace verde e pacchetto standalone Windows in D:\rde-m49-evidence\MetallariVsTruzzi_Standalone\.

Prossimi passi consigliati:
1. Collegare engine_gameplay::action_rpg_runtime::ActionRpgSession direttamente nel loop 3D di crates/engine_runtime/src/main.rs quando game.config.json indica "mode": "ActionRPG".
2. Completare il pannello visuale Prefab Overrides nell'Inspector di Dragon Editor.
3. Eseguire il soak da 60 minuti su MetallariVsTruzzi.exe e la sessione di playtest interattivo.
