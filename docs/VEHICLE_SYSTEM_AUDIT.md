# Vehicle system audit and change report

Date: 2026-12-08

## Baseline

The repository is a Rust engine workspace. Vehicle functionality is split across
`engine_gameplay` (data, seats, vehicle hierarchy and interaction),
`engine_physics` (raycast-style vehicle dynamics), `engine_world` (procedural
vehicle mesh assembly) and `engine_editor` (vehicle asset inspection and
material tools). Four concrete JSON vehicle assets are present:

| Asset | Parts | Wheels | Cameras | Articulated parts |
|---|---:|---:|---:|---:|
| Automobile | 34 | 4 | 5 | 8 |
| Urban bus | 19 | 4 | 4 | 4 |
| Motorcycle | 15 | 2 | 3 | 1 |
| Electric scooter | 9 | 2 | 3 | 2 |

The assets describe materials/paint and glass, seats, wheel locations,
interior and exterior components, camera sockets, LODs, damage roles, and
articulated parts. The shared hierarchy also has presets for cars, buses,
motorcycles, and scooters. The mesh builder synthesizes coachwork and parts at
five mesh LOD levels. The editor exposes prefab inspection, mesh LOD selection,
camera selection, interior LOD, and a material lab.

### Issue measured before the change

`engine_physics::vehicle::step_vehicle_dynamics` used a fixed 2.65 m wheelbase
for bicycle-model steering, irrespective of wheel anchors. Against the actual
vehicle axle geometry, this meant:

| Vehicle | Geometry wheelbase | Previous physics value | Error |
|---|---:|---:|---:|
| Physics default car wheel anchors | 2.65 m | 2.65 m | 0% |
| Urban bus preset | 5.85 m | 2.65 m | -54.7% |
| Scooter preset | 0.86 m | 2.65 m | +208.1% |

This changes yaw response substantially: the bus turned too sharply and the
scooter too slowly for the configured geometry.

The automobile JSON initially declared 2.75 m while its front and rear wheel
anchors were at +1.35 m and -1.32 m (2.67 m span). The declared value and Sedan
preset were aligned to the measured 2.67 m span.

## Changes implemented

- Physics derives wheelbase from finite wheel-anchor positions and the steering
  axle, so vehicles with different wheel layouts use their configured geometry.
- Configurable forward and reverse speed limits now cap the physics solver per
  vehicle class; old serialized `VehicleConfig` data receives safe defaults.
- Configurations without a valid axle span safely retain a 2.65 m fallback.
- Added validation coverage for automobile, bus, scooter and empty wheel layouts.
- Added an allocation-free wheel animation update that derives spin from traveled
  distance and steering angle from the vehicle state, using each configured
  wheel radius and steerable flag.
- Added a suspension step that accepts per-wheel ground compression samples and
  applies spring and damper forces to sprung vertical motion. The existing
  no-sample API remains stable on flat ground; the physics/runtime caller must
  supply raycast compression values to get dynamic terrain response.
- All nine gameplay vehicle presets now place their wheel anchors to match the
  configured wheelbase; the three-wheeler's rear axle and the Sedan's declared
  wheelbase were corrected as part of this alignment.
- The shared procedural mesh builder now adds alloy rim rings, five spokes and
  capped hubs to wheel meshes at LOD 0–2; it omits that detail at LOD 3–4. This
  applies to all vehicle prefabs using the builder. The LOD test verifies the
  added material geometry and its removal at distant LODs.
- The urban bus mesh now synthesizes passenger seats from its seat anchors and
  renders its handrail as a thin multi-bar frame rather than a cabin-wide block.
- PIE camera cycling now uses the selected vehicle's camera sockets, including
  socket position, look direction, FOV, exterior collision handling and a chase
  fallback. The editor preview and demo Sedan runtime now use separate meshes
  for authored moving parts; the driver can toggle the door near the vehicle,
  and PIE advances the articulated child transforms using their hinge pivots.
  Vehicle Editor viewport spawns now use the same split-mesh hydration for all
  four library prefabs; `T` toggles a door or the first available articulated
  component. Entering these actors reads their serialized mass, driving spec,
  wheels, seat and camera sockets rather than inferring a kind from the name.
  The map's automatically inserted actor remains the Sedan. Door clearance,
  seat fit and handling require an in-engine visual acceptance pass.
- PIE vehicle translation now uses a continuous oriented box cast with per-kind
  half extents (including legacy-safe defaults for saved `VehicleSpec` values),
  replacing the generic character capsule previously used for cars, buses,
  motorcycles and scooters. Blocked movement is reconciled with vehicle speed
  and heading before the kinematic target is submitted; dynamic bodies receive
  a momentum impulse computed from the vehicle/target reduced mass and relative
  speed. New contacts reduce body, engine and wheel health; PIE stores this
  state on the vehicle entity, reflects body health in the HUD and reduces
  throttle/steering based on engine/wheel condition. Category presets include
  legacy-safe vehicle mass. The extents are currently
  preset/data fields rather than measured from each rendered asset; runtime
  collision against zombie capsules limits travel and drives damage, knockback,
  hit reactions and impact SFX. Non-player world entities classified as
  `Character` are swept as well; their `Health` component is reduced when
  present, a physics body receives knockback impulse, Flesh impact audio plays,
  and `gameplay.vehicle_character_impact` is emitted for Blueprint/gameplay
  consumers. Generic animation reactions and a separate on-foot player target
  remain unintegrated (the active driver is excluded from self-collision).
- The existing idempotent seat-entry and driver lookup behavior in the working
  tree has a corresponding gameplay test.

## Verification and performance evidence

The geometry-level before/after comparison is deterministic: default car 2.65 m,
bus 5.85 m and scooter 0.86 m both before and after, while the physics value
now matches each geometry instead of remaining 2.65 m. The wheelbase calculation
uses one iterator fold and does not allocate per simulation step.

Verification run: `cargo test -p engine_physics -p engine_gameplay -p
engine_world` completed successfully (31 physics, 60 gameplay and 46 world
tests). The focused seat-entry test and wheelbase test also passed.
The focused procedural mesh tests passed for LODs, handrails and seats. Targeted
tests also passed for wheel animation, configured speed limits, suspension
compression, prefab cameras, and articulated opening/closing. The full
`cargo test --workspace` suite passed.

### Vehicle physics benchmark

`engine-cli bench-physics` was run in Release mode on Windows 11 Home with an
Intel Core i7-8700K. The historical baseline was built from commit `d39a089`;
the current build includes the geometry-derived wheelbase and sampled-suspension
path. Seven runs were made for each build. The existing 20-vehicle × 60-step
car workload measured a median of 0.0961 ms before and 0.1127 ms after (+17.3%,
about 13.8 ns per simulated vehicle step). The absolute cost remains below
0.12 ms for 1,200 vehicle steps, but this is a measured regression and should
be revisited before increasing traffic counts.

The new four-class workload runs 100 vehicles × 600 steps per class, with wheel
compression samples. Medians of seven runs for the 100-vehicle step were:

| Class | Wheelbase | p50 ms | p95 ms | p99 ms | 600-step batch ms |
|---|---:|---:|---:|---:|---:|
| Automobile | 2.67 m | 0.0191 | 0.0256 | 0.0346 | 11.18 |
| Urban bus | 5.85 m | 0.0154 | 0.0234 | 0.0323 | 9.31 |
| Motorcycle | 1.44 m | 0.0104 | 0.0198 | 0.0319 | 8.50 |
| Electric scooter | 0.86 m | 0.0105 | 0.0217 | 0.0281 | 8.45 |

These are physics-only measurements. They do not include rendering, asset load,
GPU, memory, or animation-transform costs.

Runtime FPS/frame time, draw calls, visible triangles, VRAM, asset load time,
and animation-transform cost have not been benchmarked. Visual quality still
needs editor screenshots and an interactive review; this report does not claim
an unobserved visual result.

## Remaining work

Runtime suspension update: PIE samples the active vehicle's wheel-ground
clearance using batched physics raycasts (one query-index refresh per vehicle
frame), ignores the vehicle's own rigid body, and applies per-wheel spring
compression to hydrated city-car and city-scooter wheel child transforms. The same samples drive
spring and damper forces on chassis vertical velocity and position, replacing
the old per-frame snap to terrain height. Compression follows authored radius,
rest length, spring stiffness, damping and vehicle mass; airborne vehicles fall
under gravity. Unit tests cover static load equilibrium, bump response, airborne
fall, raised/lowered terrain, missing contacts, ray ordering and ignored vehicle
geometry. Interactive visual acceptance on Palermo terrain remains open.

- Reduce the measured 17.3% physics microbenchmark regression while retaining
  geometry-correct steering and validate with repeated Release measurements.
- Run a repeatable in-engine visual and performance capture for all four assets.
- Verify raycast suspension travel visually on uneven terrain and integrate
  per-wheel spring response into non-city-car runtime vehicle renderers.
- Connect the wheel animation state to render transforms and verify wheel mesh
  rotation in the runtime; the reusable update API is now available.
- Verify vehicle collision,
  entry/exit placement and camera collision in an interactive scene.
- Compare the configured vehicle box extents against authored mesh bounds and
  verify contact behavior in an interactive PIE drive; automated checks now
  cover class sizing, backwards-compatible serialization, wall contact distance
  and speed reconciliation.
- Validate door pivot transforms and clearance against rendered vehicle meshes;
  the auto-created map demo is a Sedan, but the Vehicle Editor's viewport spawn
  now hydrates articulated meshes and prefab state for all four library classes.
  The four checked-in vehicle prefabs now persist finite local hinge pivots for
  all 15 articulated parts. Sedan hood, trunk, doors and mirrors have explicit
  values; remaining reference pivots are generated once from part geometry.
  Older serialized data remains valid and receives a fallback pivot in tools.
  Clearance against rendered meshes still needs an interactive visual pass.
- Capture frame time, draw-call, triangle, VRAM and physics metrics for near,
  medium and distant vehicle LODs.
- Extend the JSON asset workflow and presets when additional vehicle categories
  are authored; this audit found no concrete van or service-vehicle JSON asset.

## Adding a vehicle

Create a data asset using the existing schema, add a `VehicleKind` preset with
category-specific mass, drivetrain, wheel anchors and suspension values, then
add the corresponding modular hierarchy preset. Use local +Z as forward, place
wheel anchors at axle centers, mark steering wheels explicitly, and provide
camera sockets and interior/part LOD values. Open the asset in the vehicle
editor to inspect the generated mesh, materials, cameras and part hierarchy.
