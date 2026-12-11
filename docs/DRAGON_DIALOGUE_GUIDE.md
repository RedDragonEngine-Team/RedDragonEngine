# DragonDialogue Guide (WS29)

## Overview
- Canonical narrative runtime in `crates/engine_gameplay/src/{dialogue_graph,dragon_narrative_ai}.rs`.
- Supports branching dialogue graphs (`DialogueNodeDef`, `DialogueChoiceDef`), speaker metadata (name, portrait ID, emotion), voice-over cue IDs, subtitle localization keys (`loc_key`), auto-advance timers, and persistent dialogue history (`DialogueHistoryEntry`).
- **Live Conditions** (`DialogueCondition`): `Always`, `HasItem`, `MinReputation`, `MinAttribute`, `QuestState`, `FlagEquals` evaluated against `DialogueEvalContext`.
- **Event Integration**: Choices emit named gameplay/quest/Blueprint events (`emitted_events`).

## Verification
```powershell
$env:CARGO_TARGET_DIR = "D:\rde-p01-target"
cargo test -p engine_gameplay dragon_narrative_ai
```
