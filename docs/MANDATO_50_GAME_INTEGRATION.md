# MANDATO 50 — METALLARIVSTRUZZI VERTICAL SLICE & GAME INTEGRATION (`WS02`, `WS76–WS79`)

## 1. Parità Totale tra Dragon Editor (PIE) e Build Standalone (`WS02`)
`UnifiedGameplaySession` (`crates/engine_gameplay/src/m50_unified_session.rs`) e `DragonUiEguiBackend` (`crates/engine_ui/src/egui_backend.rs`) costituiscono l'unico percorso esecutivo sia in **Play-In-Editor** sia in **`engine_runtime` (Standalone)**:
- Zero logiche duplicate: `DragonInput`, `DragonPhysicsWorld` (Rapier3D), `DragonUiRuntime`, `DragonInteractionController`, `DialogueSessionManager`, `DragonNpcRuntime` + `TiledNavMesh`, `DragonTargetingSystem`, `DragonQuestRuntime` + `WorldStateStore`, `DragonTriggerSystem`, `DragonMapService`, `ShopDefinition` e `UnifiedM50SavePayload` girano in modo identico.
- Corretto anche il bug critico preesistente all'ingresso/uscita da PIE (`pie_combat.rs`) e rimossa l'uscita forzata su `Escape` in `engine_runtime` (ora `Escape` apre/chiude i layer modali e `WBP_PauseMenu`).

## 2. Contenuti Reali Integrati nella Palermo Originale (Piazza Noce)
Nel repository separato del gioco (`projects/MetallariVsTruzzi`, branch `feature/mandato-50-interactive-creation-framework`):
- **Città & Fisica**: 1.000 tile urbane indicizzate di Palermo, 14 tile attive attorno a Piazza Noce / Via Lancia di Brolo (2.200 edifici, 374 archi stradali GIS caricati nella minimappa/mappa e nel `TiledNavMesh`, 44 collider Rapier3D riparati).
- **8 NPC e Nemici Authored (`Content/NPCs/*.npc.json`)**:
  - Alleati/Cittadini: **Dario** (`npc_dario_questgiver`), **Vincenzo** (`npc_vincenzo_merchant`), **Cittadino della Noce** (`npc_cittadino_noce`), **Marco il Fonico** (`npc_marco_fonico_ws79`).
  - Ostili: **Truzzo di Pattuglia #1** (Lv.28), **Truzzo di Pattuglia #2** (Lv.29), **Truzzo Cassa** (Lv.29), **Capo Truzzo** (Boss Lv.30).
- **5 Grafi Dialogo Condizionali (`Content/Dialogues/*.dlg.json`)**: scelte ramificate su stato missione, possesso oggetti e flag `WorldState`, apertura negozio integrata e battute di vittoria post-boss.
- **2 Grafi Missione Ramificati `Race` (`Content/Quests/*.quest.json`)**:
  - `quest_battaglia_della_noce`: parla con Dario -> scegli se recuperare la chiave/aprire la porta della Sala Prove (`hold` 700 ms) ed equipaggiare la Chitarra Explorer **oppure** sbaragliare la pattuglia a mani nude -> affronta e sconfiggi il Capo Truzzo -> sblocca ricompense idempotenti e mutazioni dinamiche del quartiere (`world_mutations.json`).
  - `quest_soundcheck_politeama_ws79`: missione completa creata tramite i Creation Wizard data-driven (`WS79`) con finestra tattica custom `WBP_WS79_StageTacticalWindow.ui.json`, 6ª abilità `mvt.iron_vein_overdrive` e Blueprint `BP_WS79_StageOverdrive.bp.json`.
- **Audio Studio Integrato**: 14 WAV professionali copiati in modo non distruttivo da `D:\materiale-per-engine\Suoni fab` (`UI_Classic-Free` + `City`) in `Content/Audio/{UI,Ambience}/` con attribuzione completa.
