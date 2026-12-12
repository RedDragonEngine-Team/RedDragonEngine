# MANDATO 50 — AI URBAN NAVIGATION & TILEDNAVMESH (`WS39`)

## 1. Integrazione `TiledNavMesh` su Geometria Urbana Reale
`DragonNpcRuntime` utilizza direttamente `engine_world::tiled_navmesh::TiledNavMesh` per il pathfinding multi-tile degli NPC:
- **Baker GIS Urbano (`bake_urban_navmesh_from_gis_json`)**: costruisce le tile navigabili direttamente dai collider volumetrici degli edifici e dal grafo stradale/pedonale (`Saved/gis_fused_navmesh.json`), sottraendo le impronte AABB degli edifici (`NavObstacle`), assegnando costi ridotti a marciapiedi (`0.75`) e carreggiate (`0.90`) e registrando `OffMeshLink` (`OffMeshLinkKind::Door` / `Step`) per porte, gradini e marciapiedi.
- **Replanning, Crowd Local Avoidance & Formazioni**: gli NPC ricalcolano il percorso quando il bersaglio si sposta oltre soglia, applicano forze di separazione locale `O(neighbors)` sulla griglia spaziale per evitare sovrapposizioni in folla e mantengono `formation_offset` nei ruoli `Companion`.
- **Stuck Recovery Automatico**: ogni istanza monitora lo spostamento effettivo su finestre di `1.25s`; se un NPC rimane bloccato contro uno spigolo o ostacolo dinamico (`dist < 0.25m`), esegue uno scarto laterale e forza il replanning immediato sul `TiledNavMesh`.
