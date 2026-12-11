# DragonAI & Navigation Guide (WS25–WS28)

## AI Architecture
- **Decision Runtime** (`crates/engine_gameplay/src/ai_framework.rs`, `enemy_ai/`): Behavior Trees, Hierarchical State Machines, StateTrees, Utility AI, typed Blackboards, and GOAP action planning.
- **Perception & Simulation LOD** (`enemy_ai/perception.rs`, `dragon_narrative_ai.rs`): Sight, Hearing, Proximity, Damage perception, faction filtering, daily schedules, and 4-tier AI LOD (`Full60Hz`, `Reduced15Hz`, `Background2Hz`, `Dormant`) with combat-aggro override so active threats never stall.
- **16 Core Behaviors**: `Idle`, `Wander`, `Patrol`, `Investigate`, `Follow`, `Chase`, `Attack`, `Defend`, `Flee`, `Search`, `Retreat`, `Interact`, `Talk`, `Trade`, `AssistAllies`, `ReturnToPosition`.
- **Live Debugger Telemetry**: `DragonAiCrowdSim::debug_snapshots()` exposes real runtime active behavior, LOD tier, target, awareness, task duration, actual update counts, and blackboard key counts.

## Navigation (`crates/engine_world/src/{tiled_navmesh,nav_agent_tiled}.rs`)
- `TiledNavMesh`: tiled A* pathfinding, dynamic obstacles, off-mesh links, incremental revisioning.
- `AsyncPathRequestQueue`: priority-ordered path request queue, request cancellation, budget-bounded per-frame evaluation, and revision-keyed `PathCache`.
- `TiledNavAgent`: follows `TiledNavMesh` paths with local avoidance steering and automatic repath detection on mesh revision updates.

## Verification
```powershell
$env:CARGO_TARGET_DIR = "D:\rde-p01-target"
cargo test -p engine_world nav_agent_tiled
cargo test -p engine_gameplay dragon_narrative_ai
```
