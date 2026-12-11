# DragonQuest Guide (WS30)

## Overview
- Implemented in `crates/engine_gameplay/src/dragon_narrative_ai.rs` (`DragonQuestJournal`, `QuestRecord`, `QuestObjective`).
- **All 12 Objective Types**: `TalkToNpc`, `ReachLocation`, `CollectItem`, `DeliverItem`, `DefeatEnemies`, `Interact`, `Explore`, `Survive`, `Protect`, `Escort`, `CompleteSequence`, `TriggerEvent`.
- **Quest Features**: main/side classification, prerequisites, sequential vs parallel objectives, optional & hidden objectives, timed objectives (`tick_timers`), repeatable quests, active tracking, rewards, and JSON persistence.
- **Idempotent Event Guard**: Every `notify_event(event_uid, ...)` records `event_uid` in `processed_event_ids` so duplicate events never double-count objective progress.

## Verification
```powershell
$env:CARGO_TARGET_DIR = "D:\rde-p01-target"
cargo test -p engine_gameplay dragon_narrative_ai
```
