# MANDATO 46 — Remaining Limitations (Honest Disclosure)

1. **Costo 3-Ray Cauchy Dispersion su grandi vetrate in RTX Hybrid:** su `01_modern_living_room`, il tracciamento di 3 raggi spettrali R/G/B per ogni pixel della vetrata panoramica porta RTX Hybrid da `11.73 ms` a `18.500 ms` (`54.1 FPS`). In M47 va introdotto un flag materiale/profilo (`dispersion > 0` / profilo `Optical`) per mantenere 1-ray su vetri architettonici piani in modalità `High`/`Performance`.
2. **NVIDIA NRD (`BLOCKED`):** `cmake` è disponibile ma mancano `cl.exe` (MSVC C++ Build Tools) e il checkout locale del repository NVIDIA NRD/NRI.
3. **NVIDIA DLSS-SR/RR (`BLOCKED`):** richiede NGX AppID registrato.
4. **Raster GI Visibility (`PARTIAL`):** utilizza ancora 64 occlusori AABB invece di visibilità geometrica Ray-Query/SDF per tutte le 256 probe.
5. **Sparse Virtual Texturing & VisBuffer Nanite (`PARTIAL`):** la pipeline texture/mesh attuale regge 14.27M triangoli a 98.7 FPS e 4K a 33.4 FPS, ma SVT feedback-page e VisBuffer DAG completo sono target per M47.
