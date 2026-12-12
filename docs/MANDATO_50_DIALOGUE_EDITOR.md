# MANDATO 50 — VISUAL DIALOGUE EDITOR (`WS34`)

## 1. Integrazione nel Dragon Editor
Il **Visual Dialogue Editor** (`crates/engine_editor/src/dialogue_editor.rs`) è integrato come tab documentale nativo `EditorTab::DialogueEditor(String)` nella barra superiore del Dragon Editor (`crates/engine_editor/src/app/editor_tabs.rs`), caricando e salvando direttamente file JSON data-driven in `<Project>/Content/Dialogues/*.dlg.json`.

## 2. Funzionalità Visuali & Authoring Senza Codice
- **Palette Completa a 26 Nodi**: creazione immediata di tutti i 26 nodi `DialogueNodeKind`, comment box (`DialogueCommentBox`), gruppi logici, subgraphs, duplicazione (`Ctrl+D`), cancellazione (`Delete`), `Undo/Redo` (32 livelli) e `Auto-Layout` topologico BFS.
- **Canvas Interattivo**: griglia 24px, pan/zoom fluido, connessioni pin-to-pin con curve di Bézier cubiche, ricerca testuale live con evidenziazione gialla dei nodi corrispondenti e badge rosso per i nodi irraggiungibili.
- **Validazione Completa (`DialogueGraph::validate_with_assets`)**: rileva nodi irraggiungibili, connessioni mancanti, cicli non intenzionali, dialoghi privi di uscita (`has_cycle_without_exit`), variabili non dichiarate e asset audio/ritratto mancanti.
- **Esportazione Localizzazione**: esporta con un clic tutte le battute e scelte in `<Project>/Content/Localization/<id>_loc.json` e `<id>_loc.csv` (`key,source_text`).
- **Live Preview, Breakpoint & Step Debugger**: esecuzione interattiva dentro l'editor con supporto a breakpoint (`🔴`) sui singoli nodi, `Start Preview`, `Step / Next Line`, `Continue Breakpoint`, `Reset`, simulatore live delle condizioni (`DialogueWorldQuery`: livello, oggetti inventario, flag narrativi), `Variable & Relationship Inspector` e log completo del transcript e delle direttive runtime.
