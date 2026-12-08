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
- Configurations without a valid axle span safely retain a 2.65 m fallback.
- Added validation coverage for automobile, bus, scooter and empty wheel layouts.
- All nine gameplay vehicle presets now place their wheel anchors to match the
  configured wheelbase; the three-wheeler's rear axle and the Sedan's declared
  wheelbase were corrected as part of this alignment.
- The shared procedural mesh builder now adds alloy rim rings, five spokes and
  capped hubs to wheel meshes at LOD 0–2; it omits that detail at LOD 3–4. This
  applies to all vehicle prefabs using the builder. The LOD test verifies the
  added material geometry and its removal at distant LODs.
- The existing idempotent seat-entry and driver lookup behavior in the working
  tree has a corresponding gameplay test.

## Verification and performance evidence

The geometry-level before/after comparison is deterministic: default car 2.65 m,
bus 5.85 m and scooter 0.86 m both before and after, while the physics value
now matches each geometry instead of remaining 2.65 m. The wheelbase calculation
uses iterator folds and does not allocate per simulation step.

Verification run: `cargo test -p engine_physics -p engine_gameplay -p
engine_world` completed successfully (31 physics, 60 gameplay and 46 world
tests). The focused seat-entry test and wheelbase test also passed.
The focused procedural mesh LOD test passed after adding wheel details, and the
full `cargo test --workspace` suite passed after all changes.

Runtime FPS, p95/p99 frame time, draw calls, visible triangles, VRAM, load time,
physics cost and animation cost have not been benchmarked. This repository state
does not provide a captured baseline scene or a repeatable vehicle benchmark
run, so no runtime performance improvement is claimed. Visual quality also
requires rendering the assets in the editor; this audit did not fabricate
screenshots or claim an unobserved visual improvement.

## Remaining work

- Run a repeatable in-engine visual and performance capture for all four assets.
- Verify runtime wheel mesh rotation, suspension travel, vehicle collision,
  entry/exit placement and camera collision in an interactive scene.
- Validate door pivot transforms and clearance against rendered vehicle meshes;
  current articulation metadata alone does not establish collision-free motion.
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
