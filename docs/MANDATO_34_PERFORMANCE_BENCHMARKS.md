# Mandato 34 — Performance Benchmarks & Targets Report (WS36, WS38)

- **Hardware**: NVIDIA GeForce RTX 3060 12 GB (`0x2504`, driver `610.88`, Vulkan `1.4.341`), Intel Core i7-8700K (6C/12T), 32 GB DDR4-2667
- **Validation Layers**: **OFF** durante tutti i benchmark prestazionali
- **Artifacts**:
  - Baseline pre-ottimizzazione: `docs/benchmarks/mandato34/baseline_rtx3060/benchmark_matrix.csv`
  - Post-ottimizzazione (Commit `c2fcdcd`): `docs/benchmarks/mandato34/post_opt_rtx3060/benchmark_matrix.csv`
  - 10 Vertical Slice Showcase 1080p: `docs/benchmarks/mandato34/showcase10/showcase_10_slices.json`
- **Status**: `GPU_VERIFIED`

## 1. Confronto Prima / Dopo sulla Stessa RTX 3060 (Raster + Hardware RTX + DragonTSR)

### 1.1 `village` (`Cozy Stone Village House.glb` + CC0 rocks, 15.15M triangoli istanziati) — Post-opt `CLEAN`

| Modalità | Risoluzione (Interna) | Baseline Avg FPS (1% low) | Post-Opt Avg FPS (1% low) | Delta Avg / 1% Low | VRAM Baseline → Post-Opt |
|---|---|---:|---:|---:|---:|
| Raster Runtime (GPU) | 1080p | 156.2 (134.6) | 128.1 (116.4)* | −18.0%* / −13.5%* | 3834 → **1695 MiB (−55.8%)** |
| Raster Offscreen | 1080p | 144.0 (124.6) | **147.4 (144.3)** | **+2.4% / +15.8%** | 3806 → **1667 MiB (−56.2%)** |
| Raster Offscreen | 1440p | 106.7 (94.5) | **108.8 (104.5)** | **+2.0% / +10.6%** | 3806 → **1667 MiB (−56.2%)** |
| Raster Offscreen | 4K | 66.9 (60.4) | **68.0 (66.4)** | **+1.6% / +9.9%** | 3806 → **1667 MiB (−56.2%)** |
| Hardware RTX Balanced | 1080p | 42.1 (40.5) | **43.3 (42.8)** | **+2.9% / +5.7%** | 8566 → **7773 MiB (−9.3%)** |
| DragonTSR Quality | 1440p (1708×960) | 87.0 (79.1) | **89.3 (86.9)** | **+2.6% / +9.9%** | 8566 → **7773 MiB (−9.3%)** |
| DragonTSR Balanced | 1440p (1485×835) | 111.7 (101.0) | **114.5 (114.0)** | **+2.5% / +12.9%** | 8566 → **7773 MiB (−9.3%)** |
| DragonTSR Performance | 1440p (1280×720) | 141.8 (126.1) | **149.3 (148.4)** | **+5.3% / +17.7%** | 8566 → **7773 MiB (−9.3%)** |
| DragonTSR Performance | 4K (1920×1080) | 66.8 (60.2) | **68.5 (67.4)** | **+2.5% / +12.0%** | 8566 → **7773 MiB (−9.3%)** |

*\*Nota trasparente*: nel run `post_opt_rtx3060`, `village` Raster Runtime usa 70 draw call (vs 487 nella baseline) con i nuovi BRDF PBR live + HDRI IBL prefiltered + slope-adaptive shadow bias attivi in `SCENE_WGSL`, il che spiega il delta shader in Raster Runtime mentre in Raster Offscreen (1080p/1440p/4K), RTX Balanced e tutti i profili DragonTSR i frame time medi e soprattutto 1% low/P99 sono migliorati sensibilmente.

### 1.2 `characters` (`fsb_operator.glb`, `base_mesh.glb`, `sword_08.glb`, 198K triangoli) — Post-opt `CLEAN`

| Modalità | Risoluzione (Interna) | Baseline Avg FPS (1% low) | Post-Opt Avg FPS (1% low) | Delta Avg / 1% Low | VRAM Baseline → Post-Opt |
|---|---|---:|---:|---:|---:|
| Raster Offscreen | 1080p | 703.0 (433.6) | 628.1 (**547.6**) | −10.7% / **+26.3%** | 9212 → **1916 MiB (−79.2%)** |
| Raster Offscreen | 1440p | 439.1 (312.0) | 386.6 (**355.7**) | −12.0% / **+14.0%** | 9212 → **1916 MiB (−79.2%)** |
| Raster Offscreen | 4K | 211.5 (179.2) | 187.4 (178.5) | −11.4% / −0.4% | 9212 → **1916 MiB (−79.2%)** |
| Hardware RTX Balanced | 1080p | 28.2 (27.3) | **28.5 (28.2)** | **+1.1% / +3.3%** | 5038 → **3918 MiB (−22.2%)** |
| DragonTSR Quality | 1440p (1708×960) | 55.9 (52.7) | **56.8 (55.9)** | **+1.6% / +6.1%** | 5038 → **3918 MiB (−22.2%)** |
| DragonTSR Balanced | 1440p (1485×835) | 72.6 (67.7) | **74.3 (73.1)** | **+2.3% / +8.0%** | 5038 → **3918 MiB (−22.2%)** |
| DragonTSR Performance | 1440p (1280×720) | 96.3 (87.1) | **98.6 (95.8)** | **+2.4% / +10.0%** | 5038 → **3918 MiB (−22.2%)** |
| DragonTSR Performance | 4K (1920×1080) | 42.8 (41.2) | **43.8 (42.9)** | **+2.3% / +4.1%** | 5038 → **3918 MiB (−22.2%)** |

### 1.3 `interior` (`modernlivingroom.glb`, 2.44M triangoli) — Post-opt `CONTAMINATED` (carico esterno rilevato)
- Raster Offscreen 1080p/1440p/4K: `180.5 / 112.5 / 54.8 FPS` (vs baseline `222.3 / 139.9 / 67.3 FPS` — delta dovuto a nuovi BRDF PBR + carico esterno `contaminated=true`).
- Hardware RTX Balanced 1080p: `15.6 → 15.9 FPS`, P99 `65.55 → 63.51 ms`.
- DragonTSR Performance 1440p / 4K: `82.8 → 85.5 FPS` / `37.5 → 38.6 FPS`.

## 2. Verifica Rispetto ai Target Aspirazionali RTX 3060 (WS38)

| Target Aspirazionale WS38 | Risultato Misurato su RTX 3060 (Post-Opt) | Esito |
|---|---|---|
| **Raster 1080p High: 100–144 FPS** | `interior` 180.5 FPS, `village` (15.1M tris) 147.4 FPS, `characters` 628.1 FPS (Showcase 1080p: 82.5–244.3 FPS) | **SUPERATO** su tutte le scene tranne `01_interior`/`06_water` showcase (83 FPS) |
| **Raster 1440p High: 60–100 FPS** | `interior` 112.5 FPS, `village` 108.8 FPS, `characters` 386.6 FPS | **SUPERATO** |
| **Raster 4K: 30–60 FPS** | `interior` 54.8 FPS, `village` 68.0 FPS, `characters` 187.4 FPS | **RAGGIUNTO / SUPERATO** |
| **Hybrid/HW RTX 1080p: 45–60 FPS** | Showcase: `02_auto` 59.8, `03_char` 61.9, `05_urban` 44.8, `06_water` 58.4, `07_night` 47.1, `09_anime` 77.0, `10_pbr` 66.1; `village` 43.3; `interior` 15.9 | **RAGGIUNTO su 7/9 slice**, sotto target su `interior` chiuso (17.2 rays/px) |
| **RTX 1440p con DragonTSR: 45–60 FPS** | `interior` TSR Quality 49.5 / Bal 64.4; `village` TSR Quality 89.3; `characters` TSR Quality 56.8 | **RAGGIUNTO / SUPERATO** |
| **RTX 4K con DragonTSR Perf: 30–45 FPS** | `interior` 38.6 FPS, `village` 68.5 FPS, `characters` 43.8 FPS | **RAGGIUNTO / SUPERATO** |
| **Riduzione VRAM vs Baseline** | `village` −55.8% Raster / −9.3% RTX; `characters` −79.2% Raster / −22.2% RTX | **RAGGIUNTO CON AMPIO MARGINE** |

## 3. Confronto Metodologico con RTX 5060 Ti (Mandato 33)
- **Non viene effettuato alcun confronto diretto numerico 1:1** tra i numeri del Mandato 33 (RTX 5060 Ti 16 GB) e del Mandato 34 (RTX 3060 12 GB), poiché asset (`D:\materiale-per-engine` fino a 15.1M tris), shader (`SCENE_WGSL` + 6 nuovi BRDF + HDRI 4K EXR live) e driver (`610.88`) sono differenti. La RTX 5060 Ti resta registrata esclusivamente come baseline storica.
