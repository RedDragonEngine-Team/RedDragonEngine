# Engine overhaul: audit and progress

This is a work log, not a claim that the overhaul or acceptance scene is complete.
Keep game projects and their assets private; commit only explicitly selected engine
files. Measurements must identify the revision, build, machine and workload.

## Starting point — 2026-12-08

- Revision: `899b54f420edc4b5b68e72ddeb10d612b587e0c4`, branch `modifiche-marco`.
- Workspace: 14 engine crates and two plugins; 454 tracked files, including 308
  Rust files. `projects/` is ignored and has no tracked files.
- Windows, Intel Core i7-8700K (6 cores / 12 threads), 34,312,073,216 bytes
  physical RAM, NVIDIA GeForce RTX 3060 (driver `32.0.16.1088`); Rust `1.100.1`,
  Cargo `1.100.1`. Display configuration and exact benchmark scenarios still
  need to be recorded with the measurements. The tracked Rust files contain
  117,170 nonblank lines by PowerShell `Measure-Object -Line`.
- The first `cargo test --workspace --no-fail-fast` attempt failed while compiling
  because drive C: ran out of space; this is not a test result. A clean target
  directory on D: is being used for a repeat. Existing release executables predate
  the starting revision and cannot establish a baseline for it.

## Initial architecture inventory

These are source locations, not certification that each feature works end to end.

| Area | Existing implementation to inspect and validate |
| --- | --- |
| Core, ECS, input, events, jobs, persistence, profiler | `engine_core` (`world`, `input`, `events`, `hooks`, `persistence`, `profiler`, `streaming`); examine actual scheduling and allocation behavior. |
| Rendering, materials, textures | `engine_render` Vulkan, shaders, shadows and stylized modules; `engine_core` materials; `engine_assets` importers, DDC, cooked assets and BCn textures. |
| Physics, collisions, destruction | `engine_physics` Rapier integration, character, queries, colliders, materials, impact and vehicle modules. |
| Rig and animation | `engine_animation` skinning, retargeting, IK, state machines and combat reactions. |
| Gameplay, AI, vehicles, interaction | `engine_gameplay` combat, player controller, interaction, vehicles and enemy AI; `engine_world` navigation and traffic. |
| World, procedural content and streaming | `engine_world` city/building, geospatial, terrain, traffic and streaming modules; `engine_core` streaming. |
| Editor, blueprints, runtime | `engine_editor`, `engine_scripting`, `engine_runtime`; compare Play-in-Editor and standalone behavior. |
| Audio, UI, integration, optional plugins | `engine_audio`, `engine_ui`, `engine_ai`, `engine_cli`, `plugin_prerendered_bg`, `plugin_survival_horror`. |
| Networking and concurrency | Inspect actual runtime and transport capabilities rather than inferring them from module names or documentation. |

## Findings requiring follow-up

- The Play-in-Editor vehicle loop (`engine_editor/src/app/pie_loop.rs`) directly
  switches into a vehicle based on proximity and selects presets from names. It
  does not demonstrate seat reservation, door state or a safe entry path. The
  exit check tries the left side but uses the right side without checking it when
  left is blocked; it also does not reject exit at speed. These are source-level
  findings, not a substitute for interactive reproduction.
- The same editor loop scans entities and handles interactions separately from
  the generic `engine_gameplay::interaction` system. Inspect integration and
  performance before replacing either implementation.
- The standalone runtime imports editor source files by relative path even though
  the existing architecture test checks only manifest dependencies. Investigate
  extraction to a shared layer and add coverage before changing the boundary.
- The repository already tracks character assets outside `projects/`; their
  provenance and relationship to private game content need review. Do not add or
  republish game-specific assets as part of this work.
- The README contains historic benchmark numbers from different hardware and
  cannot serve as this revision's measured baseline.

## Open gates

1. Complete repository-wide audit and record source-backed findings; distinguish
   working integrations from isolated APIs and unverified claims.
2. Record repeatable pre-change build, tests and performance baselines, including
   hardware, workloads, limitations and frame-time percentiles where available.
3. Implement and verify generic engine fixes, prioritizing jump, combat,
   interaction, collision and vehicle control. Commit and push coherent verified
   milestones to `modifiche-marco`, excluding private game files.
4. Cover rendering, assets, physics, animation, tools and world scalability;
   retain existing useful features and measure meaningful changes.
5. Once engine capabilities are ready, resume game-specific work privately and
   execute the requested interactive acceptance scenarios; record real evidence.
6. Produce the requested final architecture, code, performance, graphics,
   gameplay, editor and reproducibility report. Missing measurements or tests
   must remain explicitly open.
