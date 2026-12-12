# MANDATO 50 — DRAGONEVENTS, TRIGGER FRAMEWORK & GAMEPLAY ACTION LIBRARY (`WS57, WS58, WS62`)

## 1. Unified Event Framework (`WS57`)
`engine_core::events::EventBus` + `EngineContext::emit_canonical_event` e `DragonTriggerSystem::subscribe_scoped_entity_event` forniscono canali tipizzati zero-serialization, dispatch immediato o differito, guardie contro ricorsione/event-storm, filtri dichiarativi (`EventFilter`) e pulizia automatica (`cleanup_destroyed_entities`) di tutte le sottoscrizioni e riferimenti quando un'entità viene distrutta.

## 2. 18 Tipi di Trigger Condivisi tra PIE e Standalone (`WS58`)
`DragonTriggerSystem` (`crates/engine_gameplay/src/dragon_triggers.rs`) valuta in modo identico in Dragon Editor PIE e nel runtime Standalone tutti i 18 trigger richiesti (`Enter`, `Exit`, `Stay`, `Distance`, `Timer`, `Collision`, `Interaction`, `Input`, `Dialogue`, `Quest`, `HealthThreshold`, `InventoryChange`, `ReputationChange`, `TimeOfDay`, `Weather`, `Animation`, `Ability`, `CustomEvent`), importando automaticamente i `TriggerVolume` della scena (`sync_world_trigger_volumes`) con supporto a `DialogueCompoundCondition`, `one_shot`, `cooldown_s`, `enable/disable` e `reset`.

## 3. Gameplay Action Library Validata a 25 Azioni (`WS62`)
`GameplayAction` espone tutte le 25 azioni canoniche riutilizzabili (`OpenUi`, `CloseUi`, `SetWidgetProperty`, `PlayUiAnimation`, `ShowNotification`, `StartDialogue`, `EndDialogue`, `StartQuest`, `CompleteObjective`, `SpawnEntity`, `DespawnEntity`, `MoveEntity`, `PlayAnimation`, `PlaySound`, `SpawnVfx`, `SetCamera`, `GiveItem`, `RemoveItem`, `EquipItem`, `ApplyGameplayEffect`, `ChangeFaction`, `SetWorldFlag`, `SaveGame`, `LoadGame`, `ChangeScene`) con validazione esplicita dei parametri (`GameplayAction::validate() -> ActionValidationOutcome`).
