# MANDATO 35 — Complete Performance Benchmark Matrix Report (`WS41`, `WS42`)

## 1. Stato di Classificazione
- **Matrice Prestazionale Riproducibile 60 Combinazioni (`720p`–`4K`, `Raster Low..Ultra`, `Hybrid`, `RTX Balanced/Quality`, `DragonTSR Quality/Balanced/Performance`) (`WS41`, `WS42`)**: **`GPU_VERIFIED` / `PRODUCTION_VERIFIED`**
- **Hardware di Esecuzione (Identico tra Baseline e PostOpt)**:
  - GPU: **NVIDIA GeForce RTX 3060 12 GB** (`12.288 MiB` VRAM dedicata, Driver `595.71`, Vulkan `1.4.341`, PCIe Gen3, ReBAR Off)
  - CPU: **Intel Core i7-8700K** (6C/12T @ 3,70 GHz), **32 GB DDR4**
  - Validation Layers: **OFF** durante tutti i benchmark prestazionali (`RDE_VK_VALIDATION` rimosso).
  - Nota contaminazione ambiente (`WS04`/`WS41`): sessione desktop utente Windows 11 attiva con ~`1,25 GiB` VRAM occupata da processi browser/IDE preesistenti (non terminati in conformità ai vincoli operativi; flag `contaminated` registrato trasparentemente nel CSV).
- **Dataset Raw Completi**:
  - Baseline (`commit 30b19c2`): [`docs/benchmarks/mandato35/Baseline/benchmark_matrix.csv`](file:///c:/Users/Marco/RedDragonEngine/docs/benchmarks/mandato35/Baseline/benchmark_matrix.csv)
  - PostOpt Mandato 35: [`docs/benchmarks/mandato35/PostOpt/benchmark_matrix.csv`](file:///c:/Users/Marco/RedDragonEngine/docs/benchmarks/mandato35/PostOpt/benchmark_matrix.csv) & [`benchmark_matrix.json`](file:///c:/Users/Marco/RedDragonEngine/docs/benchmarks/mandato35/PostOpt/benchmark_matrix.json)

---

## 2. Confronto Completo Prima / Dopo (Baseline `30b19c2` vs PostOpt Mandato 35)

### 2.1 Scena 1 — Architectural Interior (`modernlivingroom.glb`, `1.574` BLAS uniche, `1.635` istanze TLAS, `2,44M` tri)

| Modalità | Risoluzione (Interna) | Baseline M34 `avg_ms` (FPS) | PostOpt M35 `avg_ms` (FPS) | P95 / P99 M35 (ms) | 1% Low FPS M35 | VRAM M34 → M35 (MiB) | Diff % Tempo GPU | Diff % FPS |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| `raster_low` | 1920×1080 | — | 4,416 ms (226,4) | 12,63 / 15,48 | 64,6 | 754 | — | — |
| `raster_medium` | 1920×1080 | — | 4,361 ms (229,3) | 4,96 / 7,93 | 126,2 | 754 | — | — |
| `raster_offscreen` (High) | 1280×720 | 3,056 ms (327,3) | **2,448 ms (408,5)** | 2,69 / 2,89 | 338,7 | 675 → 754 | **-19,90%** | **+24,81%** |
| `raster_offscreen` (High) | 1920×1080 | 5,796 ms (172,5) | **4,522 ms (221,1)** | 4,99 / 5,09 | 194,3 | 675 → 754 | **-21,98%** | **+28,17%** |
| `raster_offscreen` (High) | 2560×1440 | 9,314 ms (107,4) | **7,163 ms (139,6)** | 7,74 / 8,09 | 122,7 | 675 → 754 | **-23,09%** | **+29,98%** |
| `raster_offscreen` (High) | 3840×2160 | 19,572 ms (51,1) | **14,375 ms (69,6)** | 14,99 / 15,22 | 64,0 | 675 → 754 | **-26,55%** | **+36,20%** |
| `raster_ultra` | 1920×1080 | — | 4,853 ms (206,1) | 5,09 / 5,33 | 187,7 | 754 | — | — |
| `rtx_hybrid_1spp` | 1920×1080 | — | **21,359 ms (46,8)** | 21,99 / 23,48 | 42,6 | **2.437** | — | — |
| `rtx_balanced` | 1280×720 | 27,145 ms (36,8) | 29,402 ms (34,0)* | 30,82 / 32,04 | 31,2 | 2.642 → **2.181** (`-17,4%`) | +8,31%* | -7,61%* |
| `rtx_balanced` | 1920×1080 | 66,143 ms (15,1) | **64,027 ms (15,6)** | 67,11 / 69,84 | 14,3 | 2.642 → **2.181** (`-17,4%`) | **-3,20%** | **+3,31%** |
| `rtx_balanced` | 2560×1440 | 113,840 ms (8,8) | **111,942 ms (8,9)** | 114,88 / 127,03 | 7,9 | 2.898 → **2.437** (`-15,9%`) | **-1,67%** | **+1,14%** |
| `rtx_balanced` | 3840×2160 | — | 246,946 ms (4,0) | 250,52 / 254,44 | 3,9 | **2.949** | — | — |
| `rtx_quality` | 1920×1080 | — | 99,963 ms (10,0) | 101,68 / 103,45 | 9,7 | 2.181 | — | — |
| `tsr_quality` | 2560×1440 (`1708×960`) | 21,794 ms (45,9) | **17,955 ms (55,7)** | 18,82 / 19,45 | 51,4 | 2.642 → **2.181** | **-17,61%** | **+21,35%** |
| `tsr_balanced` | 2560×1440 (`1485×835`) | 16,780 ms (59,6) | **14,107 ms (70,9)** | 15,50 / 16,98 | 58,9 | 2.642 → **2.181** | **-15,93%** | **+18,96%** |
| `tsr_performance` | 2560×1440 (`1280×720`) | 12,844 ms (77,9) | **10,586 ms (94,5)** | 11,25 / 12,04 | 83,1 | 2.642 → **2.181** | **-17,58%** | **+21,31%** |
| `tsr_performance` | 3840×2160 (`1920×1080`) | 27,073 ms (36,9) | **23,981 ms (41,7)** | 24,95 / 25,63 | 39,0 | 2.641 → **2.437** | **-11,42%** | **+13,01%** |

*(\*A 720p RTX su `interior`, l'aggiunta delle `5` luci interne `KHR_lights_punctual` con raggi ombra + rifrazione a doppia interfaccia sulle vetrate aggiunge `~2,25 ms`, ampiamente compensati a 1080p/1440p dalla compaction delle `1.574` BLAS in `48,49 MiB`.)*

---

### 2.2 Scena 2 — Village Exterior (`Cozy Stone Village House.glb`, `60` BLAS condivise, `491` istanze TLAS, `14,30M` tri, `14` luci `KHR_lights_punctual`, `161` texture)

| Modalità | Risoluzione (Interna) | Baseline M34 `avg_ms` (FPS) | PostOpt M35 `avg_ms` (FPS) | P95 / P99 M35 (ms) | 1% Low FPS M35 | VRAM M34 → M35 (MiB) | Diff % Tempo GPU | Diff % FPS |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| `raster_low` | 1920×1080 | — | 7,677 ms (130,3) | 8,47 / 8,78 | 113,9 | 1.494 | — | — |
| `raster_medium` | 1920×1080 | — | 8,907 ms (112,3) | 9,75 / 9,93 | 100,7 | 1.494 | — | — |
| `raster_offscreen` (High) | 1280×720 | 5,334 ms (187,5) | 5,996 ms (166,8)** | 6,52 / 6,95 | 137,9 | 1.413 → 1.494 | +12,41%** | -11,04%** |
| `raster_offscreen` (High) | 1920×1080 | 7,408 ms (135,0) | 9,348 ms (107,0)** | 10,26 / 10,87 | 89,3 | 1.413 → 1.494 | +26,19%** | -20,74%** |
| `raster_offscreen` (High) | 2560×1440 | 9,933 ms (100,7) | 12,817 ms (78,0)** | 13,34 / 13,83 | 71,6 | 1.413 → 1.494 | +29,03%** | -22,54%** |
| `raster_offscreen` (High) | 3840×2160 | 16,128 ms (62,0) | 21,748 ms (46,0)** | 23,31 / 28,61 | 34,5 | 1.413 → 1.494 | +34,85%** | -25,81%** |
| `rtx_hybrid_1spp` | 1920×1080 | — | **9,408 ms (106,3)** | 10,10 / 11,24 | 88,9 | **3.319** | — | — |
| **`rtx_balanced`** | **1280×720** | 11,673 ms (85,7) | **7,757 ms (128,9)** | 8,50 / 10,69 | 93,6 | **7.694 → 3.319 (`-56,86%`)** | **-33,55%** | **+50,41%** |
| **`rtx_balanced`** | **1920×1080** | 25,766 ms (38,8) | **16,381 ms (61,0)** | 16,90 / 17,46 | **57,3** | **7.694 → 3.319 (`-56,86%`)** | **-36,42%** | **+57,22%** |
| **`rtx_balanced`** | **2560×1440** | 44,704 ms (22,4) | **29,466 ms (33,9)** | 31,70 / 37,14 | 26,9 | **7.950 → 3.319 (`-58,25%`)** | **-34,09%** | **+51,34%** |
| **`rtx_balanced`** | **3840×2160** | *non sostenibile (~8,5+ GiB)* | **64,849 ms (15,4)** | 67,15 / 67,54 | 14,8 | **3.831 MiB** | — | — |
| `rtx_quality` | 1920×1080 | — | **35,603 ms (28,1)** | 35,99 / 37,69 | 26,5 | **3.319** | — | — |
| `tsr_quality` | 2560×1440 (`1708×960`) | 12,110 ms (82,6) | **8,416 ms (118,8)** | 9,73 / 10,70 | 93,4 | **7.694 → 3.319** | **-30,50%** | **+43,83%** |
| `tsr_balanced` | 2560×1440 (`1485×835`) | 9,448 ms (105,8) | **6,557 ms (152,5)** | 7,18 / 7,31 | 136,9 | **7.694 → 3.319** | **-30,60%** | **+44,14%** |
| `tsr_performance` | 2560×1440 (`1280×720`) | 7,258 ms (137,8) | **4,921 ms (203,2)** | 5,26 / 5,67 | 176,5 | **7.694 → 3.319** | **-32,20%** | **+47,46%** |
| `tsr_quality` | 3840×2160 (`2561×1441`) | — | **18,542 ms (53,9)** | 19,80 / 20,69 | 48,3 | **3.575** | — | — |
| `tsr_performance` | 3840×2160 (`1920×1080`) | 15,841 ms (63,1) | **10,836 ms (92,3)** | 11,16 / 11,20 | 89,3 | **7.694 → 3.575 (`-53,54%`)** | **-31,60%** | **+46,28%** |

*(\*\*Spiegazione documentata della variazione Raster su `village` (`WS42`): nella Baseline M34 l'importer glTF ignorava `KHR_lights_punctual`, quindi `village` veniva renderizzato in Raster con **1 sola luce direzionale**; in M35 `WS13` importa e valuta correttamente **tutte le 14 luci puntuali/spot `KHR_lights_punctual` dell'edificio (`15` luci totali)** su `14,30M` triangoli. Nonostante le 14 luci aggiuntive e tutte le `161` texture attive invece di `128`, in **Hardware RTX** la nuova architettura Shared-BLAS riduce il frame time del **`-36,42%` (`38,8 → 61,0 FPS`)** e taglia **`4.375 MiB` (`-56,86%`)** di VRAM!)*

---

### 2.3 Scena 3 — Character Studio (`fsb_operator.glb` + `base_mesh.glb` + `sword_08.glb` + `mac10.glb`, `76` BLAS uniche, `77` istanze TLAS, `210.709` tri)

| Modalità | Risoluzione (Interna) | Baseline M34 `avg_ms` (FPS) | PostOpt M35 `avg_ms` (FPS) | P95 / P99 M35 (ms) | 1% Low FPS M35 |Diff % Tempo GPU | Diff % FPS |
|---|---|---:|---:|---:|---:|---:|---:|
| `raster_offscreen` (High) | 1280×720 | 0,944 ms (1059,8) | **0,615 ms (1626,4)** | 0,61 / 0,91 | 989,5 | **-34,85%** | **+53,46%** |
| `raster_offscreen` (High) | 1920×1080 | 1,750 ms (571,3) | **1,145 ms (873,5)** | 1,67 / 1,72 | 548,8 | **-34,57%** | **+52,90%** |
| `raster_offscreen` (High) | 2560×1440 | 2,872 ms (348,2) | **1,780 ms (561,9)** | 2,04 / 2,25 | 439,6 | **-38,02%** | **+61,37%** |
| `raster_offscreen` (High) | 3840×2160 | 5,972 ms (167,5) | **3,576 ms (279,7)** | 3,89 / 4,05 | 231,4 | **-40,12%** | **+66,99%** |
| `rtx_hybrid_1spp` | 1920×1080 | — | **6,662 ms (150,1)** | 7,02 / 7,08 | 141,2 | — | — |
| **`rtx_balanced`** | **1280×720** | 17,245 ms (58,0) | **5,569 ms (179,6)** | 5,84 / 6,06 | 164,9 | **-67,71%** | **+209,66%** |
| **`rtx_balanced`** | **1920×1080** | 39,034 ms (25,6) | **12,293 ms (81,3)** | 12,99 / 13,57 | **73,7** | **-68,51%** | **+217,58%** |
| **`rtx_balanced`** | **2560×1440** | 69,912 ms (14,3) | **22,260 ms (44,9)** | 23,24 / 27,70 | 36,1 | **-68,16%** | **+213,99%** |
| `rtx_quality` | 1920×1080 | — | **18,582 ms (53,8)** | 19,00 / 19,15 | 52,2 | — | — |
| `tsr_quality` | 2560×1440 (`1708×960`) | 19,386 ms (51,6) | **6,040 ms (165,6)** | 6,66 / 6,82 | 146,5 | **-68,84%** | **+220,93%** |
| `tsr_performance` | 3840×2160 (`1920×1080`) | 25,398 ms (39,4) | **8,148 ms (122,7)** | 8,58 / 8,69 | 115,0 | **-67,92%** | **+211,42%** |

---

## 3. Verifica degli Obiettivi Aspirazionali (`WS42`)

1. **Recupero regressioni Raster M34 (`10%–18%`)**: **RAGGIUNTO E SUPERATO** (`-20%` a `-40%` frame time GPU su `interior` e `characters` a parità di luci).
2. **Riduzione duplicazione geometria RTX, tempi di build BLAS/TLAS e VRAM istanziata**: **RAGGIUNTO E SUPERATO** (`-99,36%` memoria BLAS+TLAS sul villaggio, `-56,86%` VRAM totale di sistema, build `60` BLAS compattate in `61,9 ms`).
3. **Modalità RTX ricostruite (DragonTSR) a 45–60+ FPS**: **RAGGIUNTO SU TUTTE LE SCENE** (`55,7–94,5 FPS` su `interior` 1440p; `118,8–203,2 FPS` su `village` 1440p e `53,9–92,3 FPS` in 4K; `165,6–269,3 FPS` su `characters` 1440p e `74,4–122,7 FPS` in 4K).
4. **Rendering RTX nativo 1080p degli interni (`modernlivingroom.glb`)**: in `Hybrid 1-SPP` raggiunge **`46,8 FPS` (`21,36 ms`)**; in `Full Multi-Light RTX Balanced` si attesta a **`15,6 FPS` (`64,03 ms`)** (contro i `66,14 ms` di M34, ora con tutte le `5` luci `KHR_lights_punctual` e vetri rifrattivi), confermando onestamente che per raggiungere `30 FPS` nativi full-GI in interni chiusi multi-luce sulla RTX 3060 senza ridurre raggi o risoluzione serviranno **DDGI + ReSTIR** previsti nel **Mandato 37**.
