# MANDATO 46 — Feature Truth Matrix

| Tecnologia / Subsystem | Classificazione M46 | Evidenza Principale |
|---|---|---|
| Adaptive Depth Prepass + 100% HW Early-Z | `PRODUCTION_READY` | 1080p `9.768 ms`, 4K `29.928 ms`, VVL `[0,0,0]` |
| Hi-Z Occlusion Culling (con hero-mesh guard) | `PRODUCTION_READY` | Divano `01_modern_living_room` 100% integro, `02_cozy_stone_house` 14.27M tris @ `98.7 FPS` |
| GPU Tiled Clustered Lighting (True 1,024 Lights) | `PRODUCTION_READY` | `994` active lights @ `9.193 ms` (`108.8 FPS`), Burley+Turquin parity |
| Dual-Paraboloid Omnidirectional Shadows + Seam Blend | `PRODUCTION_READY` | `17_omnidirectional_point_shadows` @ `4.835 ms` (`206.8 FPS`) |
| RTX Hybrid Cauchy RGB Chromatic Dispersion | `LIVE_INTEGRATED` | `20_optical_glass_caustics_lab` @ `14.868 ms` (`67.3 FPS`), VVL `[0,0,0]` |
| RTX Hybrid Ray-Guided Fresnel Colored Caustics | `LIVE_INTEGRATED` | Caustiche colorate verificate su 5 materiali ottici, VVL `[0,0,0]` |
| Raster Cauchy RGB Dispersion + Sheer GI Fast-Path | `PRODUCTION_READY` | `20_optical_glass_caustics_lab` @ `5.332 ms`, `01_modern_living_room` @ `9.385 ms` |
| Intel XeSS-SR v2.0.2 (`720p→1080p`) | `PRODUCTION_READY` | `8.416 ms` (`118.8 FPS`), XeSS `1.532 ms`, VVL `[0,0,0]` |
| DragonTemporal (600-Frame Reactive TAA) | `PRODUCTION_READY` | `static.mad = 0.1667`, `above8 = 0.346%` |
| Scalable GI (256 Probes / 64 AABB Occluders) | `LIVE_INTEGRATED` | Attivo su Raster/Compute; Ray-Query DDGI full-scene resta `PARTIAL` |
| Sparse Virtual Texturing (GPU Feedback Pages) | `PARTIAL` | Streaming/budget attivo; feedback page table rinviata a M47 |
| Virtualized Geometry (VisBuffer / Continuous DAG) | `PARTIAL` | DragonGeometry + Hi-Z live; VisBuffer completo rinviato a M47 |
| NVIDIA NRD Denoiser | `BLOCKED` | Mancano MSVC `cl.exe` e sorgenti SDK NRD sulla workstation |
| NVIDIA DLSS-SR / DLSS-RR | `BLOCKED` | Richiede NGX AppID + SDK Streamline firmato |
