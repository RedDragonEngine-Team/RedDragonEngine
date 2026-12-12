# MANDATO 50 — DRAGONMAP CARTOGRAPHIC SYSTEM (`WS63`)

## 1. Cartografia Vettoriale / GIS Condivisa tra PIE e Standalone
`DragonMapService` (`crates/engine_gameplay/src/dragon_rpg_systems.rs`) alimenta i widget `Minimap` e `WorldMap` di `DragonUI` (`CartographicViewData`):
- **7 Modalità**: `Minimap`, `WorldMap`, `LocalMap`, `InteriorMap`, `Radar`, `Compass`, `TacticalMap`.
- **Geometria Urbana Reale**: `load_cartography_from_gis_file` importa i vettori stradali/pedonali (`MapStreetPolyline`) e le impronte reali degli edifici (`MapBuildingFootprint`) dai dati GIS del progetto (`Saved/gis_fused_navmesh.json`), evitando minimappe ridotte a puntini su sfondo grigio sia in PIE sia in Standalone.
- **Navigazione & Marker**: conversione `world_to_map_uv`, `NorthUp` / `PlayerUp`, pan/zoom, maschera circolare/rettangolare/poligonale, clustering automatico dei marker vicini (`build_clustered_markers`), clamp perimetrale dei marker offscreen, griglia `discovered_fog_cells` (Fog of War), route attiva e filtro multi-piano (`active_floor`).
