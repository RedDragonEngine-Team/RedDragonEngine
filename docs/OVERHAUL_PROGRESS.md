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
  because drive C: ran out of space. Repeating with `CARGO_TARGET_DIR`, `TEMP`
  and `TMP` on D: passed: 230 tests, 0 failed, 0 ignored, across 29 test and
  documentation test binaries. Compilation emitted warnings. Logs are local at
  `D:\RedDragonEngine-codex-baseline\tests.log`. Tests are not evidence of
  visual quality or end-to-end gameplay. A fresh `cargo build --release -p
  engine_cli` took 141.44 seconds from an empty target directory, with warnings;
  this measures a cold build on this machine, not editor or game startup.
- Three sequential `engine-cli bench-physics` Release runs at the starting code
  revision (60 steps, 1,000 dynamic bodies) produced step p50/p95/p99 in ms:
  `3.0911/4.0961/4.2487`, `3.0902/4.3078/4.4232`, and
  `3.0602/4.1784/5.0309`. The same workload returned 0/1,000 ray hits and
  500/500 sweep hits, so the ray timing is not a valid successful-query
  benchmark. Full raw reports are local in `D:\RedDragonEngine-codex-baseline`.
  These isolated CPU timings do not establish frame, GPU, RAM or VRAM baselines.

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

- PIE previously passed five weights to a blend routine that treats every missing
  weight as zero; bones after index four therefore did not receive upper-body or
  melee overlay poses. Upper-body masks now follow named torso/shoulder/head
  subtrees regardless of bone ordering; full-body attacks cover all bones, and
  masks are rebuilt when the editor replaces the skeleton instead of every frame.
  PIE now resolves the attack clip from the active combo graph node instead of
  always selecting a fixed clip. The combo inspector permits editing the clip name
  and warns if the clip is not loaded;
  starting an attack with a missing clip also logs a warning. A hierarchy/blending
  regression test and active-graph selection test pass; workspace suite: 238 tests.
  This does not establish visual quality, correct authored clips for punches and
  kicks, or standalone combat integration. Those remain open.
- Combo graph edits can now be saved explicitly in the current project's
  `Content/Data/combo_unarmed.json` and `combo_weapon.json`. Assets have a schema
  version and are validated for nodes, timing windows, references and numeric
  values before loading or saving; saving writes and flushes a unique sibling
  before replacing the target. An unreadable or invalid project file is reported,
  defaults are identified as such, and editor saving for that graph is disabled
  until the file is repaired and the project reopened. Tests cover round trips,
  replacing an existing file, rejecting invalid overwrites and schema versions,
  and restoring/reporting project assets from a temporary project. The workspace
  suite passes (244 tests). No private project files were created or changed by
  this work. Exported runtime loading, graph editing beyond existing controls,
  conflict detection for external concurrent edits, and GUI acceptance tests
  remain open.
- PIE previously used the carried weapon's position for hit detection even while
  it was sheathed and the unarmed combo was active. Sheathed weapons still update
  visually, but unarmed strikes now use the attack node's socket. Weapon grips use
  the weapon's configured socket instead of a fixed hand. Bone lookup prefers an
  exact name and supports rig prefixes; its tests include both feet/hands and
  avoid confusing a hand with a finger. Missing sockets are logged. Pose data is
  cleared when the skeleton changes. The workspace suite passes (240 tests);
  actual pickup, sheathing and hit detection still need interactive verification,
  and absent pose/socket data still uses the existing positional fallback.
- Picking up a mesh with an existing physics body previously left its collider at
  the old location, and physics synchronization could overwrite the carried mesh
  pose. Its body and colliders are now suspended during carry and restored at the
  drop pose, retaining original body type and collider enabled states. Swapping
  items restores the previous item's collider; Stop PIE restores suspended bodies
  and clears transient held/combat state while retaining authored combo graphs.
  If a dropped mesh had no body, PIE may create a static AABB fallback unless the
  entity is marked `NoCollision`. Mesh AABB bodies now retain their actor-relative
  offset during physics synchronization and gizmo moves; invalid bounds are
  rejected. Tests cover query visibility, carried transforms, dynamic-body restore,
  intentionally disabled colliders, actor offsets and session-state reset; the
  workspace suite passes (252 tests). GUI pickup/drop/swap and scene restoration
  have not yet been tested interactively. Drop clearance, throwing and fully
  data-driven weapon definitions also remain open.
- Swept melee hits previously enforced `max_targets` separately on every frame,
  so a single swing could exceed its configured limit. The limit now counts the
  targets already hit during that swing. A regression test reproduces the old
  cross-frame failure and verifies that a new swing gets a fresh budget. The
  workspace suite passes (241 tests). Timing across skipped hit windows and
  authored hitbox/reaction tuning remain to be verified separately.
- Buffered combo inputs previously expired before checking whether a long frame
  had crossed the combo window, dropping valid inputs. The combat controller now
  checks the overlap between the frame, the window and the remaining input buffer,
  while retaining hit-confirm requirements and rejecting invalid time deltas.
  Regression tests cover a crossed window, expiry before the window and a
  hit-confirm transition; the workspace suite passes (245 tests). This does not
  fix or validate hitbox windows skipped by long frames, sub-frame animation
  sampling or all timing at different frame rates; those remain open.
- The editor and standalone runtime previously latched player support on contact
  but did not clear it when a collision solver reported that support had been
  lost. Both now feed resolved position and support into the shared controller,
  which preserves upward takeoff, expires coyote time after leaving a ledge and
  records landings on colliders above the sampled floor. The editor applies fall
  damage after resolving contact. Tests exercise platform-edge walking with Rapier,
  the fallback collider, coyote timing, takeoff and hard landings. The workspace
  suite passed (236 tests). Interactive editor/game verification, collision
  differences between PIE and standalone, ceiling impacts and animation quality
  are still open; this is not a claim that the entire jump flow is complete.
- PIE fall damage previously reduced health to zero without starting the combat
  death lifecycle. Fall damage now dispatches the same Blueprint damage event as
  combat damage and invokes the shared, idempotent zero-health transition; enemy
  hits use that transition too. A lifecycle test verifies attack lockout and that
  repeated zero-health checks do not restart the death timer. Workspace tests
  pass (239). Actual animation, respawn and exported-game behavior remain to be
  exercised interactively.
- The Play-in-Editor vehicle loop (`engine_editor/src/app/pie_loop.rs`) directly
  switches into a vehicle based on proximity and selects presets from names. It
  does not demonstrate seat reservation, door state or a safe entry path. The
  previous exit logic used the right side unchecked if the left was blocked, and
  permitted exit at speed. It now calls a shared gameplay exit query: the vehicle
  must be nearly stationary, and both candidates are checked for clearance and a
  reachable path. Automated tests cover speed, floor, obstacles on both sides,
  an obstructed path and excessive height difference; workspace tests pass (232).
  This is a partial fix: the vehicle is excluded from the path sweep, floor height
  still comes from the editor's sampling, and door animation, seat availability,
  standalone runtime integration and interactive verification remain open.
- PIE previously moved the vehicle actor but did not move its Rapier body; a
  dynamic body's physics sync could overwrite driving movement, and a static
  collider could remain at the old location. Entering a vehicle now temporarily
  transfers its body to position-based kinematic control, preserving the
  body-to-entity offset and restoring the original body type on exit or Stop.
  The controlled collider follows the target; exit checks flush its pending pose.
  If a vehicle has a mesh but no body, PIE can create an AABB collider on entry;
  `NoCollision` and missing geometry remain unavailable. AABB center placement
  now respects entity rotation. Wall-blocked movement reduces the arcade speed.
  Tests cover static/dynamic bodies, rotated offsets, collider queries before and
  after motion, release, rotated AABB placement and blocked-motion speed. The
  workspace suite passes (249 tests). This is not a full vehicle physics solution:
  the driving sweep is still a capsule, fallback colliders are approximate,
  vehicle configuration is still selected by name, and entering/exiting, impact
  response, scene restoration and standalone driving require interactive tests.
- The same editor loop scans entities and handles interactions separately from
  the generic `engine_gameplay::interaction` system. NPC, door and generic object
  prompts previously reported success without performing an action. They are now
  explicitly marked unavailable and pressing the key explains that no behavior is
  connected. Weapon and vehicle paths remain active. This corrects misleading
  feedback; it does not implement those interactions. Integrate and validate the
  existing reusable interaction/door systems rather than treating this as done.
- The standalone runtime imports editor source files by relative path even though
  the existing architecture test checks only manifest dependencies. Investigate
  extraction to a shared layer and add coverage before changing the boundary.
- `engine_gameplay::vehicle_hierarchy` has a test that writes four reference
  vehicles into tracked `assets/vehicles` instead of a temporary directory. The
  baseline run rewrote those files; normalized Git hashes were unchanged and the
  original checkout format was restored. The test now uses a unique temporary
  directory and its focused test passes; the repository assets remain unchanged.
- The baseline physics benchmark consistently reported no ray hits because the
  basic raycast read a stale query pipeline after insertion. `raycast` now refreshes
  it and requires mutable access; the shared refresh also propagates body teleports
  to colliders before rebuilding the query index. A regression test covers query
  after insertion, teleport and removal without a simulation step. All 25 physics
  tests and the workspace suite (231 passed) passed. Three Release benchmark runs
  now report 1,000/1,000 ray hits and 500/500 sweep hits; 1,000-body step times
  p50/p95/p99 in ms were `3.1147/4.1270/5.2176`, `3.1505/4.2421/4.5548`,
  and `3.0534/4.0025/4.1948`. No overall speedup is inferred from these samples;
  successful ray queries are not equivalent to the previous unsuccessful ones.
- `PhysicsWorld::step` previously raised every scaled timestep below 1/240 s to
  that minimum. In a one-second gravity test at normal speed this produced a body
  height of 95.0899 m at 240 updates/s but 92.3296 m at 300 updates/s, starting
  from 100 m. Short timesteps are no longer enlarged; a regression test verifies
  240 vs 300 updates/s at normal and half speed within 0.03 m. All 26 physics
  tests and the workspace suite (246 tests) pass. This does not implement a fixed
  timestep in the editor or standalone runtime: both still call the physics step
  once per frame, and the 50 ms upper clamp and render interpolation require a
  coordinated follow-up rather than being presented as solved.
- The repository already tracks character assets outside `projects/`; their
  provenance and relationship to private game content need review. Do not add or
  republish game-specific assets as part of this work.
- The glTF importer (`engine_assets/src/lib.rs`) applies name-based roughness and
  metallic overrides and does not assign imported glTF images to the material in
  that path. Audit authored values, embedded/external textures and the rendering
  path together; visual comparison and asset compatibility are required before
  declaring the character-material issue resolved.
- `cargo clippy --workspace --all-targets -- -D warnings` fails in `engine_core`
  before checking the whole workspace (four library errors and one additional
  test error). The full output is local in
  `D:\RedDragonEngine-codex-baseline\clippy.log`; do not present the workspace as
  warning-free or suppress diagnostics to make the check pass.
- The README contains historic benchmark numbers from different hardware and
  cannot serve as this revision's measured baseline.

### Vehicle terrain response follow-up

- PIE now samples terrain at the active vehicle asset's wheel positions and
  smoothly applies a bounded chassis pitch and roll. The wheel asset is cached
  when entering a vehicle; the per-frame sampler does not allocate. Two-wheel
  layouts contribute terrain pitch while preserving the driving model's lean;
  layouts with track width also receive terrain-driven roll.
- Entities named `Vespa` now use the electric-scooter profile. The generic terrain
  attitude helper has a regression test for slope response and yaw rotation.
- Van, bus and tram assets now expose six, six and eight wheel anchors matching
  their configured axle counts. Only the leading axle is steerable; regression
  coverage also checks wheelbase spans.
- PIE now seats the character at the selected asset's driver anchor, including
  the standing deck anchor for an electric scooter; the old universal fixed
  offset is only a fallback for malformed legacy assets.
- `cargo test -p engine_gameplay terrain_attitude_uses_vehicle_wheel_layout_and_yaw`
  passed; `cargo check -p engine_editor` passed. Workspace `cargo fmt --check`
  reports extensive pre-existing formatting differences across unrelated files;
  formatting was not applied repository-wide.
- Visual verification on uneven project terrain and proper 2-wheel / bus axle
  suspension remain open. No private project scene or asset was committed.

### LAS/LAZ terrain import

- The editor can now open LAS and compressed LAZ files. Point records stream in
  fixed chunks and aggregate directly into a resolution-bounded grid, keeping
  import memory proportional to terrain resolution. Ground-classified samples
  take precedence; scans without ground labels fall back to all valid returns.
- Import rejects invalid or unsupported coordinate bounds, limits the grid to
  512 by 512, fills unsampled cells from their nearest sampled cell, and emits
  a rectangular terrain grid without stretching non-square scans. With a selected
  CRS, it reprojects points to the Palermo local frame, preserves the grid's
  world origin and source CRS in serialized Terrain, and keeps mesh vertices and
  height sampling in the same coordinates. The `las` dependency is MIT licensed;
  LAZ compression is enabled through its `laz` feature.
- A generated LAS and a generated compressed LAZ fixture both pass through the
  importer test, including ground-over-building filtering. A UTM 33N fixture
  verifies world placement at the Palermo origin and a wide scan verifies aspect
  ratio. `cargo check -p engine_editor` passes. Other CRS zones/datums and
  vertical CRS conversions remain open.

### Explicit GeoJSON coordinate reference

- The editor's GeoJSON import now lets the user select WGS84/EPSG:4326 or ETRS89
  UTM 33N/EPSG:25833. Both are normalized against the Palermo origin, invalid
  ranges are rejected instead of being interpreted as degrees, and created
  actors retain a `source_crs` component.
- A Palermo control-point test confirms both coordinate systems land within 2 cm
  of one another and checks that UTM values are rejected when WGS84 is selected.
- Other CRS zones and datums remain open; LAS/LAZ Terrain now retains its
  source CRS and local world origin when imported with one of the supported CRS.

### Packaged-level physics registration

- The standalone runtime now synchronizes loaded scene meshes into Rapier using
  the same material-aware collider builder as the editor. It runs once before
  Blueprint `BeginPlay` and again after it to pick up mesh entities spawned by
  startup scripts; the existing sync is idempotent for already registered
  bodies. A runtime test verifies registration and duplicate-free repeated sync.
- Actors created later during gameplay still need an explicit incremental spawn
  hook. Standalone now checks the entity count after Blueprint/plugin updates and
  runs a sync only when that count changes; stale/deactivated entity bodies are
  pruned by the common sync. Transform/tag/component-only changes without an
  entity count change still need a dirty-world signal. Physics behavior and
  material audio in a real packaged Palermo level remain unverified interactively.

### Runtime city vehicle wheel articulation

- The procedural city-car chassis and scooter body no longer contain static
  wheel geometry. Project hydration creates four or two non-colliding wheel
  child meshes at the authored axle positions; PIE advances their spin from
  vehicle speed, steers only wheels marked steerable, and applies measured
  suspension travel. Importer tests verify both wheel meshes are separate and
  their scooter dimensions match the gameplay preset.
- `cargo check -p engine_editor` passes. Runtime visual acceptance remains to
  be captured in an interactive Palermo session.

The high-fidelity demo Sedan now omits hinged parts from its static chassis
mesh and hydrates them as transient child meshes around their authored pivots.
The nearby vehicle prompt exposes `T` to toggle a driver door; PIE advances the
hinge and writes the current articulation state back to the vehicle component.
Focused tests verify hydration and transform animation. Door clearance and
visible quality still require an interactive PIE review.

The four checked-in vehicle prefabs now store local articulation pivots for all
15 articulated parts. Sedan hood, trunk, doors and mirrors use explicit authored
values; the other reference pivots are generated once during prefab creation.
The editor uses saved pivots and retains shape-based inference for legacy assets
without the optional field. Tests cover asset loading, backward compatibility
and exact sedan door/hood values; visual clearance remains unverified.

Vehicle Editor viewport spawning now splits articulated geometry from the
chassis for all four library classes, serializes the prefab state on the actor,
and creates transient child meshes for each moving part. The PIE `T` action
opens a door where present and otherwise toggles the prefab's first articulated
component (such as the motorcycle kickstand or scooter folding stem). Spawned
vehicle collider bounds are calculated from the selected prefab's attached
part dimensions instead of using one sedan-sized box. Runtime interaction,
rendered clearances and physics behavior still need a live editor review.

Entering a Vehicle Editor spawn now restores its actual serialized driving
specification, mass, seat and wheel anchors, geometry-derived sweep bounds and
camera sockets. Vehicle-kind/name presets remain the fallback for older actors
without `VehiclePrefabState`. A focused test checks all four library prefabs;
seat entry and driving still need end-to-end PIE validation.

Loading an editor project now reconstructs procedural chassis meshes and
transient articulated children for saved `VehiclePrefabState` actors before
physics registration, and recreates missing paint materials. A bus restoration
test checks repeated hydration without duplicate children. Packaged runtime
restoration and interactive save/reload verification remain open.

PIE also batches vertical raycasts for the active vehicle's wheel anchors,
ignores its own collider, and applies measured per-wheel compression to city
car wheel-child offsets. The samples feed spring/damper forces into chassis
vertical motion; the old direct snap to the sampled floor height is removed.
The engine physics query index refreshes once per vehicle frame. Flat-load
equilibrium, bump response, airborne gravity, dip, and ignored-body cases have
automated coverage; render-level suspension travel still needs an interactive
check.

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
