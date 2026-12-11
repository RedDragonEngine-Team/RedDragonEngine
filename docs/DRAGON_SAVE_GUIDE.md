# DragonSave & DragonSettings Guide (WS34–WS36)

## DragonSave (`crates/engine_gameplay/src/dragon_services.rs`, `crates/engine_core/src/save_system.rs`)
- **Atomic Writes**: `DragonSaveManager::save_atomic` writes `.dsav.tmp` wrapped in a checksummed `SignedSaveEnvelope`, copies the previous valid `.dsav.json` to `.dsav.bak`, and atomically renames `.dsav.tmp` -> `.dsav.json`.
- **Corruption Recovery**: `load_with_recovery` verifies integrity digest and automatically falls back to `.dsav.bak` if the primary save was corrupted or truncated.
- **Schema Migration**: Automatically migrates unsigned v1 saves to `DRAGON_SAVE_SCHEMA_VERSION` (v2) while rejecting incompatible future schema versions cleanly.
- **Persisted State**: metadata (slot kind, scene, play time, version), player position & attributes, `Wallet`, `ItemStackBag`, `DragonSkillTree`, `DragonQuestJournal`, world flags, and persistent entities.

## DragonSettings & Data Diagnostics
- `DragonSettingsManager`: centralized Audio, Input, Controls, Language, Accessibility, Gameplay, UI, and Display/Graphics adapters with `apply()`, `cancel()`, `reset_defaults()`, validation, and named profiles.
- `validate_gameplay_references`: catches missing item references across Loot Tables, Crafting Recipes, and Quest Rewards.

## Verification
```powershell
$env:CARGO_TARGET_DIR = "D:\rde-p01-target"
cargo test -p engine_gameplay dragon_services
```
