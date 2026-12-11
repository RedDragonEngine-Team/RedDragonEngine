# DragonGameplay Suite Guide (WS17–WS24)

## Canonical Modules
- **GAS** (`crates/engine_gameplay/src/{gas,universal_gas}.rs`): attributes, derived formulas, modifiers, stacking effects, gameplay tags, cooldowns, and multi-phase abilities (Instant, Charged, Channeled, Toggle, Passive, Area, Projectile, Targeted, Self, Combo).
- **DragonCombat** (`unified_combat.rs`, `advanced_combat.rs`, `damage_resolution.rs`): combos, input buffering, cancel/i-frames, parry, dodge, hitstop, lock-on, weapon slots, deterministic frame-rate-independent simulation.
- **DragonInput** (`crates/engine_core/src/enhanced_input.rs`): actions, mapping contexts, modifiers, triggers (press/release/hold/tap/chord/combo), context priority, runtime rebinding.
- **DragonInteraction** (`interaction.rs`, `gameplay_templates.rs`): 16 generic presets (`Door`, `Window`, `Elevator`, `Switch`, `Button`, `Lever`, `Pickup`, `Container`, `Merchant`, `NpcConversation`, `VehicleEntryExit`, `Ladder`, `Checkpoint`, `Terminal`, `CraftingStation`, `Teleporter`) with distance, hold, lock/key, quest-state, multi-step, and cooldown rules.
- **Inventory, Economy, Loot & Crafting** (`items_inventory.rs`, `economy.rs`): atomic `Wallet` (overflow/negative-proof), `ItemStackBag` (atomic transfer), `MerchantShop` (reputation modifiers), `LootTable` (deterministic seeded rolls), `CraftingBook` (atomic craft & dismantle).
- **Progression & Skill Tree** (`factions_progression.rs`, `gameplay_templates.rs`): `DragonSkillTree` with prerequisites, passive attribute aggregation, and full point-refund `respec()`.
- **15 Genre Templates**: `GameplayActorTemplate::instantiate(kind)` covering RPG, Action, Fighting, FPS, TPS, Survival, Merchant, Enemy, Civilian, Boss, LootContainer, QuestGiver, InteractiveObject, AbilityCaster, CraftingStation.

## Verification
```powershell
$env:CARGO_TARGET_DIR = "D:\rde-p01-target"
cargo test -p engine_gameplay
```
