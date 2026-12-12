# MANDATO 50 — SOAK & PLAYTEST REPORT (`WS90`)

## 1. Stato di Esecuzione e Direttiva Utente

In conformità alla regola di trasparenza di `WS90` (*"Se il soak viene interrotto o omesso, dichiararlo esplicitamente"*):
- Alle `2026-12-12T23:48+01:00` l'utente ha esplicitamente richiesto di **tralasciare il soak continuativo da 60 minuti** e le campagne di benchmark prolungate per procedere immediatamente alla prova interattiva del progetto completo (`MetallariVsTruzzi` in PIE e Standalone).
- Il soak continuativo da 60 minuti è pertanto classificato come **WAIVED_BY_USER_DIRECTIVE** (non eseguito per scelta esplicita dell'utente).

## 2. Verifiche di Stabilità, Memoria e Playtest Eseguite

Prima della consegna sono state comunque completate tutte le verifiche funzionali e di stabilità runtime:
1. **Suite Funzionale Completa a 29 Scenari (`WS88` — `m50_certification_suite.rs`)**: verificati con successo hover, leave, click, double-click, focus, focus lost, pointer capture, `StopPropagation`, drag & drop tipizzato, modal blocking, navigazione tastiera e gamepad, MVVM data binding, animazioni spring/timeline, branching e condizioni dialoghi, percezione NPC, cancellazione interazione hold con rollback LIFO, lock-on, switch bersaglio, distruzione bersaglio agganciato senza ID pendenti, convergenza `QuestGraph::Race`, persistenza quest, prevenzione duplicazione ricompense, transazioni negozio atomiche, `QuickSave`/`QuickLoad`, override Prefab su componenti gameplay, live Hot-Reload con rollback su JSON malformato e distruzione widget/entità a metà sessione.
2. **Test End-to-End Sessione Unificata (`unified_session_end_to_end_dialogue_quest_door_combat_shop_save_and_hot_reload`)**: superato senza leak di subscription o riferimenti orfani.
3. **Avvio Reale Finestra Grafica Vulkan (Editor, PIE e Standalone)** su RTX 3060 con il progetto `MetallariVsTruzzi` (Palermo / Piazza Noce) e cattura diretta degli screenshot reali in `D:\rde-m50-evidence\TUTTI_GLI_SCREEN\`.
