# Palermo Drive: world-building and GIS comparison

Audit date: 2026-12-08

## Scope and reproducibility

The reference was cloned outside this repository at
`C:\Users\Marco\palermo-drive-reference`. Its worktree is clean and checked
out detached at `origin/main`, commit `ab186778` (2026-12-04). No source files,
world tiles, or other reference assets were copied or changed. Remote branch
refs were fetched for comparison. This document compares repository evidence;
it is not a license grant or a porting plan.

Local evidence is from the current `RedDragonEngine` worktree, primarily
`crates/engine_world/src/{gis_fusion,geo_lidar,geospatial_lidar,urban_tile_importer,cartography,traffic_signage}.rs`.

## Executive comparison

Palermo Drive is a content-complete, Palermo-specific browser world: it bakes
multiple real datasets into 1,122 committed 500 m tiles and streams them with
terrain, buildings, roads and city props. RedDragonEngine has broader reusable
Rust GIS, coordinate conversion, OSM/GTFS ingestion, provenance, manual
overrides, LiDAR point structures and tile-import code. This checkout also
contains 1,000 Palermo JSON tiles in
`projects/MetallariVsTruzzi/Content/Data/palermo_tiles/` (~129.7 MB), with a
configured 3.5 km source radius and 650 m runtime window. Its tile-coordinate
bounds have 640 missing cells; a local scan parsed all files and counted
81,486 buildings and 24,257 roads. The runtime selects up to 16 tiles,
rebuilds synchronously, and consumes buildings, roads, props and fences.
RedDragonEngine does
ship significant Palermo data; remaining differences include coverage
validation, end-to-end bake/stream behavior, and use of all tile layers. File
presence alone does not prove that the requested neighborhoods are complete.

## Feature matrix

| Area | Palermo Drive evidence | RedDragonEngine evidence | Comparison |
|---|---|---|---|
| **Source data and bake** | `tools/tiles.py` combines OSM, Comune and Regione surveys, LiDAR/DEM, transit, green areas and other open data into the committed `world/` tree. `docs/HOW-THE-CITY-IS-MADE.md` documents source precedence, coverage and bake steps. The checkout has 1,122 `world/tiles/*.json` files. | `projects/MetallariVsTruzzi/Content/Data/palermo_tiles/` contains 1,000 JSON tiles (~129.7 MB); configs identify a 3.5 km source radius and 650 m runtime radius. `gis_fusion.rs` parses supplied OSM/Overpass JSON, GTFS stops CSV and municipal volumetric JSON. `geo_lidar.rs` accepts GeoJSON and ASCII XYZ text. `urban_tile_importer.rs` imports supplied JSON tiles. | Both checkouts ship Palermo tile data. The reference documents a bake/stream pipeline; the engine selects at most 16 tiles and synchronously rebuilds, consuming buildings, roads, props and fences. Validate the engine tile grid's 640 gaps, unused layers and intended city boundary. |
| **Coordinate systems and map** | A fixed Quattro Canti local origin, documented WGS84 scale, 500 m tile grid and Palermo/Mondello coverage are defined by the bake. | `geospatial_lidar.rs` provides WGS84↔ECEF/local and UTM conversions; `gis_fusion.rs` supports metric origin and UTM conversions; `cartography.rs` has unified roads/buildings/areas/POIs/address and reverse geocoding. `GeoOrigin::palermo()` is also present in `geo_lidar.rs`. | The engine has more general coordinate APIs; the reference provides a single calibrated, populated Palermo grid and map dataset. |
| **LiDAR and elevation** | `tools/lidar.py`, `tools/lidar_raster.py`, `tools/lidar_hills.py`, `tools/dem.py` and `tools/tiles.py` process the cited national/regional LiDAR, TINITALY and Terrarium elevation inputs. The tile bake stores a 10 m near-terrain grid and a 100 m far grid, with documented source coverage, smoothing and stitching. | `geo_lidar.rs::import_lidar_xyz_to_terrain` averages ASCII XYZ samples into a height grid. `urban_tile_importer.rs` samples a supplied JSON height grid bilinearly. `geospatial_lidar.rs` contains LAS-style classification types and chunked point storage, but there is no LAS/LAZ file decoder or source-data fetch pipeline in `engine_world`'s dependencies/API. | Engine structures support point classes and terrain conversion, but native LAS/LAZ ingestion, real source rasters and a processed Palermo terrain set are not evidenced here. |
| **Buildings and roads** | OSM footprints/relations, holes and road data are merged with surveyed building volumes/heights; the bake stores measured/estimated heights and provenance-like source IDs. Runtime creates district-aware facades, roofs and landmarks. Roads/surfaces are clipped and shaped in offline tools. | `projects/MetallariVsTruzzi/Content/Data/palermo_tiles/` supplies baked district tile geometry; `urban_tile_importer.rs` builds terrain, road ribbons and architecture from JSON tiles; `gis_fusion.rs` fuses OSM and surveyed buildings/roads; `building_arch.rs` validates/generated architectural components. | Both have populated Palermo buildings and roads. The engine's tile importer currently consumes only a subset of each tile schema; visual coverage/source fidelity still needs validation. |
| **Signage and road markings** | Main `ab186778` documents traffic lights and road features; signage-specific infrastructure is on fetched `pick-signs` and `pub-signs` refs. `docs/SIGNAGE.md` (on `origin/pick-signs`) describes a 36-descriptor catalog, sign boards and atlas, tile-owned instances, crossings, road paint, parking and reserved lanes, and browser validation. `tools/signage.py` imports/validates mapped OSM records. | `traffic_signage.rs` has road classes, procedural signs/markings, traffic graph routing, OSM-tag parsing, and `SignProvenance::{RealOsm, DerivedFromRule, Procedural}`. It covers STOP/yield/no-entry/speed/parking/crosswalk/one-way/bus lane concepts. It does not contain a comparable artwork catalog, sign-atlas renderer or parking/signage import-and-preview pipeline. | The engine has useful rule/data semantics and provenance; the reference signage branch has a much fuller content/render/tool chain. |
| **Streaming and LOD** | `src/world.js` streams real 500 m tiles by distance. The city-making guide documents full, low and far-city levels, a resident triangle cap and tile build/release lifecycle. | `CityStreamingManager` indexes the 1,000 project Palermo tile files and assembles nearby JSON tiles; current configuration is 650 m and 2,200 buildings. `urban_tile_importer.rs` has detailed/low building generation. | Both have Palermo streaming inputs. Engine selection is capped at 16 nearest files and synchronously reparses/remeshes; an expanding origin-centered generation radius was identified for correction. |
| **Benchmarking and validation** | The reference contains build/browser measurement tools, JSON run records and performance reports. `docs/performance/BASELINE.md` specifies a five-run Windows 11 / i7-8700K / RTX 3060 setup with startup, heap, draw-call, triangle and frame-interval metrics. `docs/PERF.md` documents paired desktop/phone-profile comparisons and conditions. | The workspace has GIS/LiDAR/urban importer unit and acceptance tests, stress tests and physics/CLI microbenchmarks. It does not include comparable Palermo world render captures, GPU draw-call/VRAM measurements or a before/after scene baseline for this imported city pipeline. | The reference is stronger on repeatable, scene-based graphics/startup measurement; engine validation is stronger on Rust unit-level subsystem checks in the current repository. Metrics across these projects are not directly comparable. |

## Algorithms and data flow

The reference pipeline is explicitly offline:

1. Download/read source data and survey files with `tools/` scripts.
2. Reproject to a Quattro Canti local metric frame; resolve overlaps, data
   precedence and source-specific quality.
3. Bake roads, building footprints/heights, terrain grids, transit, props and
   attribution into versioned 500 m JSON tiles plus far-terrain binary data.
4. At runtime, `src/world.js` loads/releases tiles by distance; tile builders
   generate terrain, roads, facades, buildings and signage. Detailed
   documentation describes deterministic per-building style seeds, district
   palettes, height sources and tile LOD policy.

The checked-out reference includes the baked `world/` tiles but no root `data/`
directory of raw source downloads. Rebuilding therefore requires obtaining the
credited source datasets and using the project's tools; the baked files alone
do not make every source extract available for regeneration.

The engine project ships Palermo tiles but its upstream source-to-bake workflow is not evidenced as one reproducible pipeline:

1. `GisFusionWorkspace` accepts source strings and caller-provided metadata,
   parses OSM/Overpass JSON, GTFS stops and volumetric JSON, deduplicates and
   retains source IDs, applies manual overrides and produces artifacts.
2. `geo_lidar.rs` offers a simple GeoJSON feature importer and ASCII XYZ height
   rasterizer. `geospatial_lidar.rs` contains coordinate transforms, ASPRS
   class enums, chunk storage and terrain erosion utilities.
3. `urban_tile_importer.rs` turns supplied JSON tile(s) into district meshes and
   `CityStreamingManager` selects nearby files. The project includes 1,000
   committed Palermo JSON tiles; the runtime configuration limits the active
   window and importer now renders point props/fences but still ignores some
   layers such as areas/labels/transit.
4. `cartography.rs` builds a unified 2D map/reverse-geocoding model, while
   `traffic_signage.rs` handles rule-level signs/markings and routing.

RedDragonEngine already has meaningful Palermo tile content as well as general
GIS APIs. Its intended coverage boundary, source provenance, missing grid cells,
unused tile layers, streaming behavior and rendered runtime quality still need
validation. The reference's distinct source data, bake decisions, signage
catalogue and measured browser performance must not be treated as present in
RedDragonEngine.

## Signage and performance refs

Remote heads were observed on 2026-12-08. Each listed branch contains
`origin/main` as an ancestor, but its head is not an ancestor of the fetched
`origin/main`; therefore these branch-only changes are not represented by the
`ab186778` main snapshot used for the base comparison.

| Remote branch | Head | Evidence at head | Assessment |
|---|---|---|---|
| `origin/pick-signs` | `89aced80` | `docs/SIGNAGE.md`, `tools/signage.py`, `src/signage/*`, parking/marking tools and tests; head commit unifies depth-write/polygon-offset behavior to fix road-paint z-fighting. | Signage and paint feature branch; not merged into fetched main. |
| `origin/pub-signs` | `b1d0ba0e` | Pub/street business sign legibility change; commit states it reuses meshes/textures without extra draw calls/triangles. Branch history includes signage and performance work. | UI/prop signage branch; not merged into fetched main. |
| `origin/perf-parked` | `cfda001d` | Slices new tile bounding-box work to avoid a reported 25–34 ms draw-time stall on a throttled phone test; includes sign/perf work in its history. | Performance branch; not merged into fetched main. |
| `origin/perf-city-build` | `964dd90f` | Merges fixed vehicle parts by material (reported Garage car meshes 43→29, lapa 29→27); preceding commits move car construction into a worker and report a throttled-phone build step around 135–180 ms→about 75 ms. | Vehicle/build performance branch; not merged into fetched main. |
| `origin/perf-big-update` | `14bf3d51` | Reports first on-foot frame around 120 ms and vehicle-build stall about 210 ms→105–160 ms using pre-sized typed arrays, with byte-identical baked geometry. | Larger performance/content branch; not merged into fetched main. |

These are commit-log claims and repository reports, not measurements independently
rerun during this audit. The measured report values describe their recorded
browser/device setups only.

## Licenses and reuse boundary

The reference states that its **code** is MIT (`LICENSE`), while map/data
products are separately licensed. Its README identifies baked OSM-derived
`world/`, `palermo-data.js`, `props-data.js`, `context-data.js` and
`assets/ui/startmap.json` as ODbL; it separately credits LiDAR, TINITALY,
Comune/Regione surveys, transit and other inputs under their named CC BY or
source-specific terms. `docs/HOW-THE-CITY-IS-MADE.md` and the world manifest
carry source/attribution detail. These are the reference repository's own
statements; review each source's current terms before any reuse.

No reference data or assets have been brought into RedDragonEngine. This
comparison only links to repository evidence. Any future data reuse must carry
the required attribution and satisfy the applicable ODbL share-alike and
source-specific obligations; the reference's MIT code license does not license
its data by itself.

## Source links

Reference links are pinned to observed commits:

- [Palermo Drive main README at `ab186778`](https://github.com/EBonura/palermo-drive/blob/ab186778/README.md)
- [MIT code license at `ab186778`](https://github.com/EBonura/palermo-drive/blob/ab186778/LICENSE)
- [City data-to-build guide](https://github.com/EBonura/palermo-drive/blob/ab186778/docs/HOW-THE-CITY-IS-MADE.md)
- [Tile schema and bake docs](https://github.com/EBonura/palermo-drive/blob/ab186778/docs/TILES.md)
- [Offline world baker](https://github.com/EBonura/palermo-drive/blob/ab186778/tools/tiles.py), [LiDAR tools](https://github.com/EBonura/palermo-drive/blob/ab186778/tools/lidar.py), [hill LiDAR](https://github.com/EBonura/palermo-drive/blob/ab186778/tools/lidar_hills.py), [TINITALY DEM](https://github.com/EBonura/palermo-drive/blob/ab186778/tools/dem.py)
- [Baked world manifest](https://github.com/EBonura/palermo-drive/blob/ab186778/world/manifest.json)
- [Performance report](https://github.com/EBonura/palermo-drive/blob/ab186778/docs/PERF.md), [Windows baseline method/results](https://github.com/EBonura/palermo-drive/blob/ab186778/docs/performance/BASELINE.md)
- [Signage design on `pick-signs` at `89aced80`](https://github.com/EBonura/palermo-drive/blob/89aced80/docs/SIGNAGE.md), [OSM signage importer](https://github.com/EBonura/palermo-drive/blob/89aced80/tools/signage.py)
- [Tile culling performance change at `cfda001d`](https://github.com/EBonura/palermo-drive/commit/cfda001d)
- [City/build performance change at `964dd90f`](https://github.com/EBonura/palermo-drive/commit/964dd90f), [typed-array/worker change at `14bf3d51`](https://github.com/EBonura/palermo-drive/commit/14bf3d51)

Engine source links in this repository:

- [GIS fusion](../crates/engine_world/src/gis_fusion.rs)
- [GeoJSON and XYZ import](../crates/engine_world/src/geo_lidar.rs)
- [Geospatial transforms and LiDAR structures](../crates/engine_world/src/geospatial_lidar.rs)
- [Urban tile importer/streaming](../crates/engine_world/src/urban_tile_importer.rs)
- [Cartography and reverse geocoding](../crates/engine_world/src/cartography.rs)
- [Traffic signage and routing](../crates/engine_world/src/traffic_signage.rs)
