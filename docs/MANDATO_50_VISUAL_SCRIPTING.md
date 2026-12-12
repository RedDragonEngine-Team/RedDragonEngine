# MANDATO 50 — VISUAL SCRIPTING ACROSS ALL 18 SUBSYSTEMS (`WS59, WS60`)

## 1. Evoluzione del Blueprint Engine Esistente (`WS59`)
Senza creare un secondo motore di Visual Scripting, `engine_scripting` supporta eventi, variabili tipizzate (`Single`, `Array`, `Set`, `Map`, `Struct`), funzioni, macro, custom events, condizioni, loop con budget, sequenze, switch, riferimenti a entità/asset (`ObjectRef`, `ClassRef`, `SoftObjectRef`), timer, azioni latenti, `WaitForEvent` e subgraphs, con salvataggio relativo al progetto (`<Project>/Content/Blueprints/*.bp.json`).

## 2. Catalogo Nodi Tipizzati per Tutti i 18 Sottosistemi (`WS60`)
`crates/engine_scripting/src/m50_subsystem_nodes.rs` (`build_m50_18_subsystem_node_catalog`) espone nodi tipizzati e validati per ciascuno dei 18 sottosistemi canonici:
`DragonUI`, `DragonInput`, `DragonPhysics`, `DragonInteraction`, `DragonDialogue`, `DragonNPC`, `DragonTargeting`, `DragonQuest`, `DragonAnimation`, `DragonAudio`, `DragonFX`, `DragonCamera`, `GameplayAbilities`, `Inventory`, `Equipment`, `SaveLoad`, `WorldState` e `SceneManagement`.
