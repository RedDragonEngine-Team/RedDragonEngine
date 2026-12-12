# MANDATO 50 — DRAGONEVENTS, TRIGGER FRAMEWORK & ACTION LIBRARY (`WS57–WS59`)

## 1. Trigger Framework Canonico (`crates/engine_gameplay/src/dragon_triggers.rs`)
`DragonTriggerSystem` fornisce un sistema unificato, deterministico e data-driven (`Content/Data/triggers.json`) per l'attivazione di eventi spaziali, temporali e di stato senza codice Rust custom:

- **18 Archetipi di Trigger (`TriggerArchetype`)**:
  1. `BoxVolume` (AABB orientabile 3D)
  2. `SphereVolume` (raggio 3D)
  3. `CapsuleVolume`
  4. `ProximityTrigger`
  5. `LineOfSightTrigger`
  6. `InteractionTrigger`
  7. `DialogueEventTrigger`
  8. `QuestStateTrigger`
  9. `CombatStateTrigger`
  10. `EnemyDefeatedTrigger`
  11. `GroupClearedTrigger`
  12. `ItemAcquiredTrigger`
  13. `EquipmentChangedTrigger`
  14. `TimerTrigger`
  15. `TimeOfDayTrigger`
  16. `WorldStateTrigger`
  17. `ThresholdAttributeTrigger`
  18. `SequenceStepTrigger`
- **Filtri, Cooldown e Persistenza**: ogni `GameplayTriggerDef` supporta `actor_filter` (`PlayerOnly`, `Faction`, `SpecificActor`, `Any`), `once_only`, `max_activations`, `cooldown_s`, `prerequisite_condition` (`DialogueCompoundCondition`) e serializzazione completa dello stato `fired_count` nei salvataggi atomici.

## 2. `GameplayActionLibrary` — 25 Azioni Componibili (`WS58`)
Ogni trigger, nodo dialogo, mutazione `WorldState` o nodo Blueprint può emettere una lista ordinata di `GameplayActionDirective` eseguite da `UnifiedGameplaySession`:
- **UI & Feedback**: `OpenUiScreen`, `CloseUiScreen`, `PushNotification`, `ShowFloatingBanner`, `PlaySoundCue`, `TriggerVfxPreset`, `CameraImpulse`.
- **Narrativa & Missioni**: `StartDialogue`, `StartQuest`, `AdvanceQuestObjective`, `SetWorldStateBool`, `SetWorldStateInt`, `SetWorldStateString`, `AddNarrativeTag`.
- **Mondo, NPC & Combattimento**: `SpawnNpcGroup`, `DespawnActor`, `SetDoorLocked`, `SetInteractableEnabled`, `OpenMerchantShop`, `GrantItem`, `RemoveItem`, `GrantCurrency`, `GrantAbility`, `HealActor`, `TeleportActor`.

## 3. Event Bus Canonico e Prevenzione Loop Ricorsivi (`WS59`)
- Tutti gli eventi UI (`CanonicalUiEvent`), interazione (`InteractionEvent`), dialogo, quest (`QuestNotificationEvent`) e combattimento transitano attraverso code tipizzate con guardia di profondità massima per frame (`MAX_EVENT_CHAIN_DEPTH = 16`) e `processed_event_uids`, prevenendo cascate ricorsive infinite tra trigger e mutazioni `WorldState`.
