# World Builder, GIS and LiDAR: audit and delivery status

Updated: 2026-12-08. This document distinguishes implemented code paths from product-level capabilities and real data coverage. A parser or procedural generator is not evidence that Palermo has been populated.

## Current repository evidence

- `engine_world::geo_lidar` imports GeoJSON polygons, lines, points and ASCII XYZ/CSV. GeoJSON supports `Polygon` with interior rings, `MultiPolygon`, `LineString`, `MultiLineString`, `Point` and `MultiPoint`; it assumes WGS84 longitude/latitude and uses the engine's ellipsoid-based local metric projection. It does not read or transform source CRS metadata. XYZ parsing is text-only; it rejects non-finite samples and fills empty height-grid cells from the nearest valid sample.
- `engine_editor::project_io` reads supported GeoLidar assets as UTF-8 text. Its GeoJSON path calls `import_geojson_city`; supported text XYZ files go to the ASCII terrain importer. `.las` and `.laz` are classified so the editor can show an explicit unsupported-format error before reading either as text. No operational GeoTIFF/COG, shapefile, GeoPackage, CityGML, 3D Tiles, WMS/WFS, or other listed-format reader was found in the import path.
- The native import picker advertises `.geojson` and `.xyz` only. It is not the requested multi-stage world import wizard, GIS source manager, or asynchronous job workflow.
- `engine_world::gis_fusion` provides in-memory OSM/GTFS/manual feature fusion and completeness reporting. `geospatial_lidar` has in-memory point-cloud chunking and ground-point DTM reconstruction. `urban_tile_importer` accepts a bespoke JSON tile format and builds batched geometry. These modules do not collectively provide source-file support for the requested formats.
- `UrbanWorldEditorState` edits a procedural urban model. GIS source provenance, CRS transformation selection, licensing gates, and persistent GIS dataset management are not connected to this UI. Generic asset license governance exists elsewhere but is not applied to GIS source imports.
- The local private project `projects/MetallariVsTruzzi/Content/Data/palermo_tiles/` contains 1,000 baked JSON tiles (129.7 MB decimal). `.gitignore` explicitly excludes all `/projects/` as private and says they must never be tracked in the generic engine repository; these files are not versioned and will not be published with the engine changes. All 1,000 files parsed as valid JSON in a one-off scan and contain 81,486 building records and 24,257 roads; their schema also has areas, fences, props, labels, streets, quays, structures, tram and terrain fields. The configured grid has 640 missing cells in its full rectangular bounds; file-level coverage includes all 154 tile centers within the configured 3.5 km disk (188 tiles intersect that disk). This establishes substantial local Palermo data coverage, but not geometry/source correctness or coverage of every Palermo neighborhood. The project's 3D runtime config is narrower: 650 m stream radius and 2,200-building cap. The `assets/` tree itself has no GIS tiles, and no second-city import fixture was found.
- Tile payloads contain data beyond what the runtime importer currently consumes. `urban_tile_importer` now imports buildings, roads, point props and fence polylines. Areas, labels, streets, `gt`, quays and other fields are still not integrated. Sign and marking placement is partly cyclic/procedural rather than derived from those tile source tags.
- Palermo Drive is a separate open-source browser game. Its README describes 500 m baked tiles generated from OpenStreetMap, municipal/regional open data, national LiDAR and elevation models, with two streamed LODs, terrain checks, and tools in that project. Its data and offline pipeline are not present in this repository. See [Palermo Drive](https://github.com/EBonura/palermo-drive) and `PALERMO_DRIVE_COMPARISON.md` for the detailed comparison and licensing notes.

## Mandate coverage

| Area | Status in this repository | Evidence / next concrete work |
|---|---|---|
| Palermo Drive analysis and comparison | Complete | Separate clean clone and evidence-based report in `PALERMO_DRIVE_COMPARISON.md`; no reference assets were copied. |
| 8-step import wizard, region map, async jobs, cancellation/checkpointing | Not implemented | Current dialog queues files and invokes synchronous import. Build a staged import job model before UI polish. |
| Broad vector/raster/LiDAR/3D/service formats | Not implemented | Current operational support is narrow GeoJSON and ASCII XYZ/CSV. Add a parser registry and explicit unsupported errors before claiming support. |
| GIS source manager, provenance and persistence | Partial foundation only | `GisSourceMetadata` exists in memory; persist source records and connect governance/license checks. |
| CRS, datum, UTM/ECEF/ENU and precision controls | Partial foundation only | Some coordinate helpers exist, but imports do not use source CRS metadata or offer origin/CRS selection. |
| LiDAR Studio, LAS/LAZ/COPC/E57, out-of-core classification and visualization | Not implemented | Current cloud utilities consume already-decoded in-memory points; no source-file LAS/LAZ reader or editor workflow. |
| DTM/DSM separation, interpolation and quality metrics | Partial foundation only | DTM reconstruction from ground-classified points exists. No robust file ingestion/validation workflow or full DTM/DSM product path. |
| Independent GIS layers and selective regeneration | Partial procedural layer model | World model layers exist; GIS datasets and regeneration dependency graph are not wired into the editor. |
| Buildings, roads, signage, props, vegetation, sea and terrain | Partial city tile import | Runtime imports buildings/roads and now renders tile props/fences; areas, labels, city-accurate tagged signage, vegetation inventory and sea remain incomplete or unverified. |
| Non-destructive overrides, conflict handling and diffs | Partial editor foundations | GIS source-to-generated-object lineage and conflict resolution are not established. |
| Tiling, streaming, LOD/HLOD and bake/DDC | Partial engine foundations | Generic streaming/DDC and bespoke urban tile importer exist. No Palermo tile set or end-to-end city bake pipeline found. |
| Gameplay/AI integrations | Partial foundations | GIS-derived routing/traffic integration and city-wide validation are not established. |
| Core/plugin/game separation | Partial architecture | Modules exist, but format-specific plugin capabilities and import contracts need explicit boundaries. |
| World validator and performance metrics | Partial validation code | GIS completeness and generic benchmarks exist; no end-to-end import/generation/FPS/RAM/GPU benchmark on city data. |
| Palermo-wide and second-city completion gates | Partial / not met | 1,000 private, ignored project tiles provide local coverage but are not shipped in the engine repository. Their configured 3.5 km coverage disk and 650 m active runtime window do not prove full requested neighborhood coverage; the grid also has gaps. A second-city fixture is absent. Validate sources, coverage geometry, and every tile, then run a second-city import. |

## Implemented correctness fix

The import executor now rejects `.las` and `.laz` before trying to decode them as UTF-8/XYZ, and reports that these formats are unsupported. The importer description explains the actual `.geojson` and text `.xyz` path. Classifier and rejection tests were added. GeoJSON, XYZ and file-read errors are also now reported to the import history and logger instead of disappearing silently. This fixes incorrect/silent error handling but does not add LAS/LAZ or raster support. The broader registry still needs to keep every advertised extension aligned with its parser.

The urban tile importer now generates separate props and fence meshes, reads direct arrays and the project's `{ "items": [...] }` prop shape, grounds props using the tile elevation grid, and updates those layers during PIE streaming. A delayed-entity test covers a tile layer that appears after the initial load. A synthetic importer fixture checks prop/fence geometry and placement. These meshes are visual only at present; source tags, interactivity, collision and authored material variation remain open.

The GeoJSON path now preserves Polygon interior rings and emits every polygon part in a MultiPolygon instead of dropping holes or all but the first ring. It also turns road-tagged `LineString` and every road-tagged `MultiLineString` part into road ribbons, taking a bounded width from `width` or `lanes`; `MultiPoint` now spawns each point with a stable per-point entity name. Regression fixtures check topology, multipart output, road bounds, finite vertices and point counts. `GeoOrigin::to_local_xz` now uses the shared WGS84 ellipsoid-based metric projection instead of constant meters-per-degree factors; imports still assume WGS84 because source CRS metadata is not interpreted. Sparse ASCII XYZ grids now use a nearest-sample breadth-first fill rather than leaving unsampled cells at zero, and non-finite samples are ignored; this is a basic gap fill, not a classified DTM/DSM workflow.

Verification: `cargo test --workspace` passed after the props/fences layer change; a focused `cargo test -p engine_editor -p engine_world` also passed with 8 editor tests and 50 world tests, including the new streaming/geometry cases. This validates current unit/integration tests; it does not demonstrate real-city rendering quality or unsupported format capabilities.

## Completion gates still open

1. Implement and test each advertised format (or remove it from UI claims); validate malformed, empty, sparse, and CRS-tagged inputs.
2. Connect coordinate reference metadata and source licensing to import validation and persisted project state.
3. Implement resumable/asynchronous imports, provenance-backed GIS layers, selective regeneration, and deterministic baking.
4. Obtain and document legally usable Palermo-wide sources; generate and audit every tile, not only a spawn region.
5. Run the exact same import/validation pipeline on a second city.
6. Connect GIS provenance/tags to signage and prop semantics, and add collision/interaction only where the data supports them.
7. Measure import time, bake time, tile counts, geometry sizes, memory, CPU/GPU/frame time and loading behavior on representative hardware and real data.
8. Verify visual/gameplay results in the editor and runtime, including terrain, roads, buildings, signage, vegetation, streaming boundaries and map coverage.

## Palermo data and runtime scope

`projects/MetallariVsTruzzi/Content/Data/gis_fusion_config.json` identifies a Palermo origin, 3,500 m source radius, ETRS89/UTM33N volumetric source, OSM and GTFS metadata. `urban_lidar_config.json` sets a 650 m local runtime radius, 500 m tiles and a 2,200-building cap. A one-off local scan parsed all 1,000 tile JSON files and counted 81,486 buildings and 24,257 roads. The 40-by-41 coordinate bounding grid has 640 missing cells, and the 3.5 km circle does not cover all outlying districts named in the mandate. The audit has not independently validated tile geometry against the cited source data. The generic engine repository intentionally excludes private projects, so a fresh clone will not include this data.

The streamer truncates each selection to 16 nearest tiles and reloads/rebuilds synchronously. A bug that expanded the mesh-generation radius with distance from the origin has been fixed: geometry/terrain now stays in a fixed-radius window around the viewer. A regression test passes at the origin and after moves of 2.5–3 km. The importer now consumes building, road, point-prop and fence payloads. It still ignores areas, labels, streets, transit and other tile layers; the source-aware signage parser is not connected to tile import.

The requested mandate is therefore not complete yet. The codebase has useful engine foundations and the ignored local project has substantial Palermo tiles, but this repository does not contain a production GIS import toolchain or an independently verified complete all-Palermo world.
