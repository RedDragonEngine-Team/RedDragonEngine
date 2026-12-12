# MANDATO 50 — UNIFICAZIONE PIE / STANDALONE E INTEGRAZIONE METALLARIVSTRUZZI (`WS02`, `WS68–WS78`)

## 1. Eliminazione della Divergenza tra PIE e Standalone
Prima di `M50-H`:
- **Dragon Editor PIE** sopprimeva `UiTree` (`viewport_overlay.rs`) e disegnava un HUD `egui` procedurale separato in `action_rpg_pie.rs`.
- **Standalone (`engine_runtime`)** conteneva un renderer UMG parziale a soli 5 widget (`Panel`, `Text`, `ProgressBar`, `Button`, `Image`), ignorava gli altri 55+ widget `DragonUI`, non inoltrava gli eventi puntatore alle schermate UI quando `inventory_open` era falso e usava `Escape` per terminare forzatamente il processo anziché aprire il menu di pausa.

Con **`M50-H`** entrambi gli ambienti eseguono esattamente la stessa catena canonica:
1. **`UnifiedGameplaySession`** (`crates/engine_gameplay/src/m50_unified_session.rs`):
   - Carica dinamicamente dal progetto (`Content/` e `Saved/`) tema `.theme.json`, schermate `.ui.json`, `protagonist.json`, `abilities.json`, `items.json`, `shops.json`, `.npc.json`, `.dlg.json`, `.quest.json`, `interactables.json`, `triggers.json`, `world_mutations.json` e `Saved/gis_fused_navmesh.json`.
   - Governa `DragonUiRuntime`, `DragonInteractionController`, `DialogueSessionManager`, `DragonNpcRuntime` + `TiledNavMesh`, `DragonTargetingSystem` + `SweptAttackWindow`, `DragonQuestRuntime` + `WorldStateStore`, `DragonTriggerSystem`, `DragonMapService`, `ShopDefinition`, `GameplayNotificationCenter` e `UnifiedM50SavePayload` (`F5` / `F9`).
   - Espone `reload_asset_file` (`WS83`) per l'hot-reload non distruttivo durante PIE con protezione contro JSON malformati.
2. **`DragonUiEguiBackend`** (`crates/engine_ui/src/egui_backend.rs`):
   - Unico backend di rendering UI utilizzato da **Dragon UI Designer**, **Dragon Editor PIE** (`viewport_overlay.rs`) e **Standalone Runtime** (`engine_runtime/src/main.rs`).
   - Disegna sia i layer 2D (`HUD` + modali/dialoghi/menu nello stack `UiLayerStack`) sia le proiezioni 3D world-space (`EnemyNameplate`, reticolo Lock-On giallo `[ ]`, frecce offscreen, fumetti ambientali NPC, pin missione e numeri danno).
3. **`Standalone Packager`** (`crates/engine_editor/src/packager.rs`):
   - Copia automaticamente `Content/`, `Saved/gis_fused_navmesh.json`, `Saved/gis_fused_pois.json` e `Saved/ui/*.ui.json` nella build esportata, garantendo parità cartografica, di navigazione AI e di UI tra Editor e Standalone.

## 2. Isolamento Architetturale Verificato
- Zero riferimenti a `MetallariVsTruzzi`, `Palermo`, `Noce`, `Truzzi` o `mvt.*` in `crates/engine_*` (verificato dalla suite automatica `engine_core::tests_architecture`).
- La modalità Survival Horror in `engine_runtime` si attiva esclusivamente quando `project_template == "SurvivalHorror"`, eliminando qualsiasi interferenza con progetti Action RPG o di altri generi.
