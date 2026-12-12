# MANDATO 50 — SHARED MODULAR ARCHITECTURE (WS02)

## 1. Principio Architetturale Fondamentale

**Dragon Editor**, **Play In Editor (PIE)** e **Standalone (`engine_runtime`)** condividono gli stessi sistemi canonici, gli stessi formati serializzati e lo stesso ciclo di aggiornamento deterministico. Nessuna logica specifica di `MetallariVsTruzzi` (nomi, fazioni, colori, abilità, quartieri o tasti hardcoded) è ammessa nei crate `crates/engine_*`.

```mermaid
flowchart TD
    Proj["Project Data (projects/MetallariVsTruzzi)\n.ui.json / .theme.json / .dialogue.json / .quest.json\nabilities.json / items.json / npcs.json / .bp.json / GIS"]
    Core["engine_core\nEngineContext • World ECS • PersistentId • Reflection\nDragonInput + EnhancedInput • EngineTickController • EventBus • WorldSavePackage • PrefabLibrary"]
    Phys["engine_physics\nDragonPhysicsWorld (Rapier3D) • Spatial & LOS Queries"]
    Anim["engine_animation & engine_audio\nSkeletal Rig / Sockets / Blend • DragonAudio / MetaSound"]
    UI["engine_ui (100% Game-Agnostic)\nDragonUiRuntime • UiTree • Layout/Responsive • Advanced Gauge/Shapes\nThemeTokens • Capture/Target/Bubble Events • Timeline/Springs • MVVM Binding\nDragonUiEguiBackend & UiPaintCompiler"]
    Script["engine_scripting\nBlueprintGraph • Debugger & ExecutionBudget • GameplayActionLibrary"]
    Game["engine_gameplay & engine_world\nUnified Gameplay Session • DragonInteraction • DragonDialogue\nDragonNPC + DecisionRuntime + TiledNavMesh • DragonTargeting\nDragonQuest + WorldState • DragonMap • Inventory & MerchantShop"]
    Ed["engine_editor\nDragon UI Designer • Dialogue/Quest/NPC/Targeting Editors\nCreation Wizards • Universal Inspector • PIE Host"]
    Run["engine_runtime\nStandalone Vulkan Game Host"]

    Proj --> UI
    Proj --> Game
    Proj --> Script
    Core --> Phys
    Core --> Anim
    Core --> UI
    Core --> Script
    Phys --> Game
    Anim --> Game
    UI --> Ed
    UI --> Run
    Game --> Ed
    Game --> Run
    Script --> Game
    Script --> Ed
    Script --> Run
```

---

## 2. Grafo Dipendenze dei Crate (Zero Cicli)

1. **`engine_core`**: Kernel privo di dipendenze verso UI, gameplay, rendering o editor. Contiene `World`, `EntityId`, `PersistentId`, `AssetRegistry`, `AssetCatalog`, `DragonInput` + `EnhancedInputSubsystem`, `EngineTickController`, `EventBus` + `HookRegistry`, `PrefabLibrary`, `ReflectionRegistry` e `WorldSavePackage`.
2. **`engine_physics` / `engine_animation` / `engine_audio`**: Dipendono esclusivamente da `engine_core` (e librerie matematiche/fisiche).
3. **`engine_ui`**: Dipende esclusivamente da `engine_core` (+ `egui`, `earcutr`, `image`, `serde`, `ron`). **Zero dipendenze** da `engine_gameplay`, `engine_render` o `engine_editor` (verificato dal test automatico `test_mandato_13_ui_layer_isolation_and_zero_game_hardcoding`). Ospita sia `DragonUiRuntime` sia `DragonUiEguiBackend` e `UiPaintCompiler`.
4. **`engine_world`**: Dipende da `engine_core` e `engine_physics` (`TiledNavMesh`, GIS cartography, streaming).
5. **`engine_gameplay`**: Dipende da `engine_core`, `engine_physics`, `engine_animation`, `engine_audio`, `engine_world`, `engine_ui` (solo modelli dati/binding MVVM) per orchestrare `DragonInteraction`, `DragonDialogue`, `DragonNPC`, `DragonTargeting`, `DragonQuest`, `WorldState`, `Inventory/Shop` e la sessione runtime unificata.
6. **`engine_scripting`**: Dipende da `engine_core`, `engine_physics`, `engine_gameplay`, `engine_ui` per esporre nodi Blueprint tipizzati e `GameplayActionLibrary` con `BlueprintDebugger` ed `ExecutionBudget`.
7. **`engine_editor`** e **`engine_runtime`**: Due host indipendenti (`engine_runtime` **non** dipende mai da `engine_editor`, verificato da `test_mandato_14_runtime_isolation_and_scene_switch_memory_reclamation`) che istanziano e aggiornano la medesima pipeline runtime canonica!

---

## 3. Ownership dei Dati, Handle e Identificatori Persistenti

- **Entity Handles & Identità Persistente**:
  - `EntityId` (`u64`): identificatore runtime veloce all'interno di `World`.
  - `PersistentId` (`Uuid` / stringa stabile su `Entity::persistent_id` e `NpcDefinition::persistent_id`): chiave immutabile utilizzata da `WorldSavePackage`, `NarrativeMemory`, `DragonQuestJournal`, `WorldStateStore` e `PrefabInstanceLink` per garantire che lo streaming di quartieri/NPC o il riavvio del gioco preservino stato narrativo, inventario, porte aperte e relazioni.
  - **Weak Entity References nei Sottosistemi Eventi/UI/Targeting**: `DragonEvents`, `DragonTargeting` e `DragonUiRuntime` referenziano le entità tramite `EntityId` validati ad ogni tick contro `World::contains(id)` + pulizia automatica tramite `EventBus::unsubscribe_owner(SubscriptionOwner(entity_id))`, eliminando crash o dangling pointer quando un'entità o un widget viene distrutto durante una callback (`WS11`, `WS45`, `WS57`).
- **Asset Handles**:
  - Tutte le mesh e texture passano per `AssetRegistry` + `AssetCatalog` (`AssetGuid` deterministico + deduplicazione content-hash Blake3).
  - Gli asset data-driven di gioco (`.ui.json`, `.uiprefab.json`, `.theme.json`, `.dialogue.json`, `.quest.json`, `.npc.json`, `.bp.json`, `items.json`, `abilities.json`, `factions.json`) sono referenziati tramite percorsi relativi alla root del progetto (`Content/...` o `Saved/...`) — mai tramite path assoluti locali.

---

## 4. Ordine Deterministico di Aggiornamento (`EngineLifecycleStage`)

Governato da `EngineContext::tick_controller` (`EngineTickController`, `fixed_dt = 1/60 s`, `max_catchup_steps = 4`):

1. **`Input`**: `EnhancedInputSubsystem::tick(raw_dt)` -> `EngineContext::sync_dragon_input(0.14)` -> routing verso `DragonUiRuntime` (se un layer modale/dialogo/menu è attivo o il puntatore è catturato dalla UI, `DragonInput` blocca/consuma gli input gameplay evitando click accidentali sul mondo 3D).
2. **`FixedUpdate` & `PhysicsStep`**: Avanzamento deterministico `DragonPhysicsWorld` (Rapier3D), `DragonCharacterController`, hitbox/hurtbox swept e query spaziali.
3. **`PhysicsEvents`**: Estrazione collisioni/trigger -> `TriggerFramework` -> pubblicazione su `EventBus` / `BlueprintGraph` (`EventOnOverlap`).
4. **`GameplayUpdate`**:
   - `DragonInteraction` (rilevamento proximity/ray/cone/LOS, avanzamento hold/multi-stage, rollback su interruzione).
   - `DragonNPC` (percezione FOV/udito/LOS partizionata spazialmente, `DecisionRuntime` BT/SM, movimento su `TiledNavMesh`, AI LOD).
   - `DragonTargeting` (scoring bersagli, hard/soft lock-on, timeout occlusione, validazione area GAS).
   - `UniversalCombatant` / `UniversalAbilityRunner` (finestre attacco, combo, consumo energia, cooldown).
   - `DragonDialogue` & `DragonQuest` & `WorldStateStore` (valutazione condizioni, avanzamento grafi, transazioni ricompense idempotenti).
   - `BlueprintExecutionEngine` (esecuzione nodi con `ExecutionBudget` per frame e `GraphDebuggerState`).
5. **`Animation` & `TransformPropagation`**: Aggiornamento state machine scheletriche, weapon sockets (es. chitarra 2-hand IK), propagazione gerarchia trasformazioni e proiezione world-to-screen per `FloatingAnchorManager` (nameplate e marker).
6. **`LateUpdate`**: Camera spring-arm, collisione camera, lock-on framing, camera shake/impulse, push incrementale delle proprietà cambiate nel `ReactiveBindingStore` MVVM di `DragonUiRuntime`, step di `UiAnimator` (timeline/keyframes/springs) e patch `UiLayoutCache`.
7. **`RenderExtract` & `Rendering`**: Estrazione mondo 3D HDR (Vulkan 1.3 M48/M49 Anime Cel/Outline + PBR + GI) seguita dal compositing nitido a risoluzione nativa di `DragonUI` (separato da TAA, motion blur e tone mapping 3D, `WS17`).
8. **`Audio` & `Cleanup`**: Flush `AudioCommandQueue` su `DragonAudio` / MetaSound, flush code eventi differite (`EventBus::flush_deferred`, `swap_broadcast_buffers`), rimozione entità/widget marcati per distruzione e rilascio sottoscrizioni (`unsubscribe_owner`).

---

## 5. Isolamento PIE, Hot Reload e Compatibilità Versioni

- **PIE Isolation (`WS85`)**: All'ingresso in Play In Editor l'editor effettua uno snapshot isolato del `World` di authoring, di `WorldStateStore` e di `DragonUiRuntime`; `Stop` ripristina integralmente lo stato di authoring senza contaminare la scena originale, salvo salvataggio esplicito richiesto dall'utente.
- **Live Hot Reload (`WS83`)**: `DragonUiRuntime`, `DialogueSessionManager`, `DragonQuestJournal`, `DragonNpcRegistry` e `BlueprintLibrary` tracciano `revision` / timestamp dei file JSON del progetto e riapplicano modifiche a UI, temi, dialoghi, quest, statistiche, abilità e NPC durante PIE con validazione preventiva e rollback automatico se un JSON modificato è invalido.
- **Schema Versioning (`WS67`)**: Ogni asset serializzato (`UiPrefab`, `UiTheme`, `DialogueGraph`, `QuestGraph`, `NpcDefinition`, `WorldSavePackage`) include un campo `schema_version: u32` con migrazione esplicita retrocompatibile e scrittura atomica (`.tmp` -> rename + `.bak` + checksum Blake3 per i salvataggi).
