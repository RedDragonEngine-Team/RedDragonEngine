# MANDATO 50 — ZERO-RUST AUTHORING CHALLENGE & CREATION WIZARDS (`WS79`, `WS80`)

## 1. Obiettivo della Sfida (`WS79`)

Verificare concretamente che **Dragon Editor** e la pipeline data-driven di **RedDragonEngine** permettano di creare, collegare, salvare, riaprire, testare in **Play In Editor (PIE)** ed esportare in **Standalone** tutti e 12 gli elementi richiesti da `WS79` **senza modificare una singola riga di codice Rust** per il contenuto di gioco.

---

## 2. Strumenti Editor Implementati (`WS80`)

Il modulo [`crates/engine_editor/src/creation_wizards.rs`](../crates/engine_editor/src/creation_wizards.rs) espone sia nella Top Bar (`Gameplay & Simulazione -> ✨ Dragon Creation Wizards (Zero-Rust)...` e menu `▾ Opzioni PIE`) sia tramite `CreationWizardService` le procedure guidate con validazione live, quick-fix, asset picker e template ricercabili:

1. **Create NPC Wizard** -> genera normali file `Content/Data/npcs/<id>.npc.json` e opzionalmente istanzia l'attore di scena con componente riflesso `DragonNpc`.
2. **Create Dialogue Wizard** -> genera `Content/Dialogues/<id>.dlg.json` validati (`DialogueGraph::validate()`) con almeno 3 scelte ramificate, condizioni narrative, consegna oggetti e avvio quest.
3. **Create Quest Wizard** -> genera `Content/Quests/<id>.quest.json` validati (`QuestGraphAsset::validate()`) con nodi `Race` (percorsi alternativi convergenti), `Objective`, `Reward` transazionali idempotenti e `Success`.
4. **Create Interaction Wizard** -> aggiorna `Content/Data/interactables.json` con archetipi condizionali (`Door` con chiave + hold + rollback, `Pickup`, `Examine`).
5. **Create Pickup Item Wizard** -> aggiorna `Content/Data/items.json` (`ProjectItemCatalog`) e genera punti di raccolta 3D.
6. **Create Enemy Wizard** -> genera archetipi ostili/boss `.npc.json` con rotta di pattuglia su `TiledNavMesh`, cono visivo/uditivo, livello, HP e profilo `DragonTargeting`.
7. **Create Ability Wizard** -> aggiorna `Content/Data/abilities.json` (`AttackData` swept hitbox `ArcSweep` / `RadialShockwave`, costo energia, cooldown, hitstop, camera shake).
8. **Create UI Wizard & Create HUD Wizard** -> generano schermate `DragonUI` `Content/UI/<name>.ui.json` liberamente modificabili nel **Dragon UI Designer**, inclusi `GaugeBar` trapezoidali non rettangolari con delayed damage trail e widget con stati `Hovered`, `Focused`, `Pressed` e `WidgetEventRule` (`OnHoverStart`, `OnFocus`, `OnClick`, `OnPointerLeave`).

---

## 3. Matrice dei 12 Elementi Collegati della Sfida (`WS79`)

Tutti e 12 gli elementi sono stati generati come puri asset JSON nel progetto `projects/MetallariVsTruzzi` e verificati anche in isolamento tramite il test automatico `zero_rust_creation_wizards_generate_all_12_ws79_linked_assets_and_load_in_unified_session`:

| # | Requisito `WS79` | Asset Generato (Zero-Rust JSON) | Collegamento Funzionale |
|---|---|---|---|
| 1 | Nuovo NPC | `Content/Data/npcs/npc_marco_fonico_ws79.npc.json` (`npc.marco_fonico_ws79`) | Collegato a `dlg.marco_fonico_ws79` e `quest.soundcheck_politeama_ws79` |
| 2 | Nuovo dialogo (>= 3 scelte) | `Content/Dialogues/dlg_marco_fonico_ws79.dlg.json` | 3 scelte (`accept_ws79`, `ask_mixer_ws79`, `later_ws79`), avvia la missione ramificata |
| 3 | Nuova missione ramificata | `Content/Quests/quest_soundcheck_politeama_ws79.quest.json` | Nodo `Race` (raccogli `item.plettro_acciaio_iron_vein` OPPURE sblocca `attiva_banco_mixer_ws79`) -> converge su `DefeatEnemy` `truzzo.cassa_neon_ws79` -> `Reward` |
| 4 | Nuovo oggetto raccoglibile | `item.plettro_acciaio_iron_vein` in `Content/Data/items.json` + pickup `6102` | Raccoglibile in Piazza Noce, soddisfa il Ramo A della missione e funge da chiave per il mixer |
| 5 | Nuova interazione condizionale | `Banco_Mixer_Backstage_WS79` (`actor_id: 6105`) in `Content/Data/interactables.json` | Richiede `item.plettro_acciaio_iron_vein`, hold `600 ms` con rollback su rilascio anticipato, completa `attiva_banco_mixer_ws79` |
| 6 | Nuovo nemico | `Content/Data/npcs/enemy_truzzo_cassa_ws79.npc.json` (`truzzo.cassa_neon_ws79`) | Pattuglia 2 waypoint, percezione visiva `19m` / uditiva `15m`, bersaglio finale della missione `WS79` |
| 7 | Nuova abilità | `mvt.iron_vein_overdrive` in `Content/Data/abilities.json` | `RadialShockwave` `6.4m`, `84` danni, `30` energia, `4.2s` cooldown, camera shake + hitstop |
| 8 | Nuova barra HP personalizzata | `Authored_CustomTrapezoidHPBar` in `Content/UI/WBP_WS79_StageTacticalWindow.ui.json` | Forma trapezoidale inclinata (`skew_x: -18.0`, `chamfer: [8, 2, 10, 2]`), gradiente multi-stop, delayed damage trail, binding MVVM `Player.Health` / `Player.HealthTrail` |
| 9 | Nuova finestra UI | `WBP_WS79_StageTacticalWindow_Window` in `Content/UI/WBP_WS79_StageTacticalWindow.ui.json` | Finestra angolare spostabile e chiudibile con tema `Metal Anime` |
| 10 | Nuovo widget con hover, focus, click e leave | `Authored_InteractivePulseButton` in `Content/UI/WBP_WS79_StageTacticalWindow.ui.json` | `StateStyleOverride` per `Hovered`, `Focused`, `Pressed` + 4 `WidgetEventRule` (`OnHoverStart`, `OnFocus`, `OnClick`, `OnPointerLeave`) |
| 11 | Nuovo evento personalizzato | `evt.ws79_stage_overdrive` -> `trg.ws79_custom_pulse_event` in `Content/Data/triggers.json` | Emesso dal click sul widget UI (#10) e dal Blueprint (#12), intercettato da `DragonTriggerSystem` per mostrare toast e completare l'obiettivo `attiva_banco_mixer_ws79` |
| 12 | Nuovo comportamento visuale | `Content/Blueprints/BP_WS79_StageOverdrive.bp.json` | Catena `EventBeginPlay -> Blueprint.DragonUI.OpenScreen -> Blueprint.DragonQuest.StartQuest -> FireHook(evt.ws79_stage_overdrive)` |

---

## 4. Verifica di Persistenza e Parità PIE / Standalone

- **Chiusura e Riapertura**: Tutti i 12 asset sono salvati su disco in formato JSON deterministico UTF-8 senza BOM e ricaricati integralmente da `UnifiedGameplaySession::load_from_project_dir`.
- **Parità PIE e Standalone**: Sia `crates/engine_editor/src/app/pie_combat.rs` + `viewport_overlay.rs` sia `crates/engine_runtime/src/main.rs` istanziano la medesima `UnifiedGameplaySession` e il medesimo `DragonUiEguiBackend`, garantendo comportamento identico bit-per-bit tra Play In Editor ed eseguibile standalone esportato tramite `packager.rs`.
