# MANDATO 46 — WS12: Virtualized Geometry & High-Density Mesh Rendering

## 1. Validazione su Geometria Ad Alta Densità
- **Scena `02_cozy_stone_house` (`14.270.408` triangoli instanziati, 483 draw calls):**
  - Raster Full 1080p: **`10.135 ms` (`98.7 FPS`)**.
  - RTX Hybrid 1080p: **`5.223 ms` (`191.4 FPS`)**.
- **Fix M46 Hi-Z Occlusion Culling (`render_frame.rs`):** aggiunta guardia `world_radius > 1.25` per proteggere le grandi hero mesh concave/curve da falsi positivi Hi-Z, mantenendo lo speedup Early-Z + Hi-Z su tutti i prop secondari.
- **Classificazione onesta:** DragonGeometry meshlet/cluster foundation + Hi-Z GPU culling sono `LIVE_INTEGRATED`; un VisBuffer full-Nanite con continuous DAG LOD runtime resta `PARTIAL`.
