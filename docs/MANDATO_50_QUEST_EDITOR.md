# MANDATO 50 — VISUAL QUEST GRAPH EDITOR (`WS54`)

## 1. Integrazione nel Dragon Editor
Il **Visual Quest Graph Editor** (`crates/engine_editor/src/quest_editor.rs`) è integrato come tab documentale nativo `EditorTab::QuestEditor(String)` nel Dragon Editor, caricando e salvando file `.quest.json` in `<Project>/Content/Quests/`.

## 2. Authoring Visuale, Validatore & Simulatore Percorsi Alternativi
- **Palette & Inspector Completi**: creazione di tutti i nodi `QuestGraphNodeKind`, selezione dei 25 tipi di obiettivo `CanonicalObjectiveKind`, configurazione prerequisiti, NPC quest giver, marker 3D/mappa e ricompense transazionali (`QuestRewardSpec`), con supporto `Undo/Redo`.
- **Validazione Strutturale (`QuestGraphAsset::validate`)**: identifica riferimenti/target mancanti, nodi irraggiungibili, cicli indesiderati (DFS cycle check), assenza di uscita `Success` e obiettivi impossibili (`required_count == 0` o `target_key` vuota).
- **Simulatore Live**: permette di avviare la missione dentro l'editor, inviare eventi obiettivo per testare percorsi alternativi (`Race` / `Branch`), evidenziare i nodi attivi in verde sul canvas e verificare le ricompense assegnate.
