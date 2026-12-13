# MANDATO 51 — Gameplay Polish Report

## Correzioni di stabilità, mondo e flusso di gioco
- **Contatto col suolo su Piazza Noce (`d1bea84`)**: l'isola pedonale `urban_finish_piazza_island` è rialzata a `Y = 0.185 m`. In `engine_runtime` e `m50_unified_session` è stato aggiunto lo snap automatico tramite raycast statico (`snap_position_to_ground`) allo spawn del giocatore, degli NPC e degli interattivi (con gestione distinta tra primitive cubo centrate e mesh 3D con origine ai piedi/ruote).
- **Prop di scena (`6023342`)**: sostituito il cubo grigio/blu segnaposto di `Scooter_Elaborato_ViaLanciaDiBrolo` con `mesh_city_scooter` + `mat_scooter_cyan`.
- **Dialoghi (`199cf5f`)**: aggiunta navigazione scelte da tastiera (`ArrowUp/Down`, `Enter`, `1..4`) in PIE e Standalone; impedita la riattivazione accidentale di interazioni o attacchi nel frame di chiusura del dialogo (`dario-prompt.png` -> `dario-talk.png` -> `dario-choices.png` -> `dario-answer.png` -> `dario-advance.png`).
- **Diario missioni e Inventario (`9888ce9`, `b7bfaa9`)**: visibilità immediata del titolo e del riepilogo missione prima dell'accettazione e formattazione multi-riga dei dettagli oggetto.
- **Gestione input runtime (`8b20655`, `1a38520`)**: azzeramento stato tasti alla perdita di focus finestra e bufferizzazione delle pressioni brevi tra redraw successivi.

## Validazione end-to-end
- `m50_unified_session::tests::unified_session_end_to_end_dialogue_quest_door_combat_shop_save_and_hot_reload` — **PASS**
- `m50_certification_suite::ws88_all_29_functional_and_edge_case_scenarios` — **29/29 PASS** (dialoghi, quest ramificate/race, porte con chiave, pickup, inventario, equipaggiamento, negozio, combattimento, salvataggio/caricamento atomico e hot-reload).
