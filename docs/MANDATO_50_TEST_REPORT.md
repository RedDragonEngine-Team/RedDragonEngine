# MANDATO 50 — FUNCTIONAL, ARCHITECTURE & INTEGRATION TEST REPORT (`WS88`, `WS91`)

## 1. Riepilogo Campagne di Test Eseguite

| Suite / Modulo | Test Superati | Test Falliti | Evidenza |
|---|---:|---:|---|
| `engine_gameplay --test m50_certification_suite` (`WS88` 29 scenari + `WS86/87` benchmark) | **2 / 2** (`29 / 29` scenari) | **0** | `D:\rde-m50-evidence\TEST_LOGS\ws88_29_functional_scenarios.md` |
| `engine_core` (`dragon_input`, `reflection`, `prefab`, `tests_architecture` zero-game-hardcoding) | **83 / 83** | **0** | `crates/engine_core/src/{reflection,prefab,tests_architecture}.rs` |
| `engine_ui` (`dragon_ui`, `advanced_system`, `egui_backend` — 60+ widget, triangolazione `earcutr`, MVVM, `Capture->Target->Bubble`, DnD) | **Suite completa verde** | **0** | `crates/engine_ui/src/{dragon_ui,advanced_system,egui_backend}.rs` |
| `engine_gameplay` (`dragon_interaction`, `dialogue_graph`, `dragon_npc`, `dragon_targeting`, `dragon_quest`, `dragon_triggers`, `dragon_rpg_systems`, `m50_unified_session`) | **162 / 162** | **0** | `crates/engine_gameplay/src/m50_unified_session.rs` |
| `engine_editor` (`creation_wizards::tests` — 12 asset `WS79` generati con zero Rust + verifica progetto reale `MetallariVsTruzzi`) | **2 / 2** | **0** | `crates/engine_editor/src/creation_wizards.rs` |

---

## 2. Matrice Completa dei 29 Scenari Funzionali ed Edge-Case (`WS88`)

| # | Scenario | Esito | Evidenza Verificata |
|---:|---|---|---|
| 1 | Hover | **PASS** | `OnPointerEnter` / `OnHoverStart` su widget interattivo |
| 2 | Leave | **PASS** | `OnPointerLeave` / `OnHoverEnd` con pulizia `hovered = None` |
| 3 | Click | **PASS** | `OnClick` emesso su press+release primario sullo stesso target |
| 4 | Double click | **PASS** | `OnDoubleClick` rilevato entro finestra temporale di 350 ms |
| 5 | Focus | **PASS** | `OnFocusReceived` assegnato alla pressione sul widget |
| 6 | Focus lost | **PASS** | `OnFocusLost` su `BtnA` al trasferimento focus verso `BtnB` |
| 7 | Pointer capture | **PASS** | `pointer_captured_by` mantenuto durante il trascinamento fuori dai bordi |
| 8 | Event propagation | **PASS** | `StopPropagation` verificato: fase `Target` eseguita, fase `Bubble` soppressa sul parent |
| 9 | Drag and drop | **PASS** | `TypedDragPayload::InventoryItem` avviato e cancellato/rilasciato con `OnDragCancel` pulito |
| 10 | Modal blocking | **PASS** | `UiLayerKind::Modal` blocca `DragonInput` gameplay e lo ripristina al `pop_layer` |
| 11 | Keyboard navigation | **PASS** | Navigazione spaziale direzionale da tastiera `BtnA -> BtnB` |
| 12 | Gamepad navigation | **PASS** | Navigazione spaziale D-Pad Gamepad `BtnB -> BtnA` |
| 13 | Data binding | **PASS** | Dirty MVVM binding incrementale aggiorna `GaugeBar` a `42.5` solo sui path modificati |
| 14 | UI animation | **PASS** | Animazione `Spring` valuta `ScaleX = 1.090` senza allocazioni per frame |
| 15 | Dialogue branching | **PASS** | Selezione scelta #0 instrada verso `Branch A` ed esegue direttive |
| 16 | Dialogue conditions | **PASS** | Scelta con requisito `Lv.20` mostrata disabilitata con motivazione a `Lv.5` |
| 17 | NPC perception | **PASS** | Cono visivo/uditivo NPC ostile rileva il giocatore ed emette transizione AI |
| 18 | Interaction cancellation | **PASS** | Rilascio anticipato su `Hold` multi-stadio annulla in ordine LIFO lo stadio parziale |
| 19 | Lock-on | **PASS** | Aggancio bersaglio canonico `DragonTargetingSystem` (`locked = Some(101)`) |
| 20 | Target switching | **PASS** | Cambio bersaglio laterale (`flick_dir > 0`) passa da `101` a `102` |
| 21 | Target destruction | **PASS** | Rimozione bersaglio agganciato pulisce `locked_target` senza riferimenti pendenti |
| 22 | Quest branching | **PASS** | Nodo `Race` con percorsi alternativi converge su `Success` al completamento del ramo B |
| 23 | Quest persistence | **PASS** | Roundtrip JSON completo di `DragonQuestRuntime` tramite `PersistenceManager` |
| 24 | Reward duplication | **PASS** | `transaction_id` idempotente blocca qualsiasi seconda erogazione di XP/oggetti |
| 25 | Inventory transaction | **PASS** | Acquisto negozio atomico + rollback completo su fondi insufficienti o inventario pieno |
| 26 | Save/Load | **PASS** | Quicksave/Quickload atomico `UnifiedM50SavePayload` ripristina attributi (`HP = 111.0`), quest e inventario |
| 27 | Prefab overrides | **PASS** | Diff proprietà componenti gameplay (`DragonNpc`) + propagazione con `PreserveInstanceOverride` |
| 28 | Hot reload | **PASS** | JSON malformato rifiutato senza crash; asset `.ui.json` valido ricaricato live in sessione |
| 29 | Scene transition | **PASS** | Rimozione differita widget durante callback + cambio scena senza dangling ID |

---

## 3. Bug Reali Individuati dalla Certificazione e Risolti Prima della Consegna
1. **`pie_combat.rs` — reset sessione all'ingresso PIE**: rimossa un'assegnazione duplicata `self.m50_session = None;` nel ramo `"remove" => "WBP_MainMenu"` che azzerava la sessione appena avviata.
2. **`dragon_rpg_systems.rs` / `dragon_npc.rs` — schema GIS Palermo (`GAP-11`)**: aggiunto `#[serde(default, alias = "road_graph")]` e ordinamento radiale attorno allo spawn del giocatore, caricando tutte le strade ed edifici reali di Piazza Noce nella minimappa e nella World Map.
3. **`dragon_ui.rs` — rilascio Drag & Drop su area vuota**: aggiunto dispatch automatico di `OnDragCancel` e pulizia di `active_drag` quando il pulsante del mouse viene rilasciato fuori da qualsiasi widget.
4. **`dragon_quest.rs` — serializzazione `BTreeMap<u64, T>` in `PersistenceManager`**: convertito `save_to_persistence` / `load_from_persistence` a roundtrip JSON string-backed compatibile con mappe indicizzate da `QuestNodeId` (`u64`).
