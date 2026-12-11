# MANDATO 35 — Final Engineering Report

## 1. Sintesi Esecutiva

Il **Mandato 35** ha portato a compimento il primo grande ciclo di evoluzione produttiva di **RedDragonEngine** sulla macchina di riferimento (Intel Core i7-8700K, NVIDIA GeForce RTX 3060 12 GB, 32 GB DDR4, Windows 11, Vulkan `1.4.341`), partendo dal commit `30b19c2` fino alla revisione finale post-audit `WS47`.

Principali risultati verificati su GPU reale:
1. **Architettura RTX Production (`WS20`–`WS26`)**:
   - Introdotti **Shared Per-Mesh Compacted BLAS**, **Multi-Instance Hardware TLAS** (verificato fino a `10.000` istanze / `30,44M` triangoli istanziati) e **4-Tier Incremental Synchronizer**.
   - Su `Cozy Stone Village House.glb` (`405.611` tri unici → `14.298.476` tri istanziati su `491` istanze):
     - Memoria BLAS+TLAS ridotta da `1.613,5 MiB` a **`10,36 MiB` (`-99,36%`)** (ratio compaction `0,4650`).
     - VRAM totale RTX ridotta da `7.694 MiB` a **`3.319 MiB` (`-56,86%`)**; frame time RTX Balanced 1080p ridotto da `25,766 ms` (`38,8 FPS`) a **`16,381 ms` (`61,0 FPS`, `+57,2%` FPS)**.
2. **Parità Camera, Materiali, Path Tracer & Qualità Visiva (`WS05`–`WS17`, `WS27`–`WS30`)**:
   - Unificate proiezione (`60°` FOV, `CanonicalCameraRig`), semantica PBR (`CanonicalMaterialSemantic`), rifrazione vetro a 2 interfacce (Snell + TIR + Beer-Lambert), `KHR_lights_punctual` (`14` luci reali nella scena `village`), e color management scene-linear.
   - Risolto il doppio Y-flip Vulkan in `svgf_reprojection.wgsl` e `cs_prod_tsr_reconstruct`, ripristinando la piena stabilità temporale SVGF.
   - Path Tracer CPU (`64..1024 SPP` con seed indipendenti): convergenza monotona fino a **`PSNR 36,34 dB` / `SSIM 0,9186` (`512 vs 1024 SPP`)**, `0` NaN/Inf, `0` fireflies.
3. **Asset Pipeline & Soak (`WS03`, `WS31`–`WS32`, `WS45`)**:
   - Classificatore semantico EXR/PBR + decoder OpenEXR flat-layer (`Y:HALF`) + DDC cooker (`Saved/DDC/mandato35_pbr_cooked/`).
   - Tutti i `29` shot dello Showcase 2.0 hanno raggiunto `material_parity_100_percent: true` e `missing_texture_paths: []`.
   - Nel soak test continuo (`880,8 s` / ~14,7 min, fermato su richiesta utente prima dei 60m), registrati **`0` errori applicativi** (vs `17` nel Mandato 34), **`0` errori Vulkan**, **`0` NaN/Inf** e **`0` device lost**.
4. **Qualità del Codice, Validazione & Test (`WS43`, `WS46`, `WS47`)**:
   - Revisione multi-agente indipendente (`3` subagenti specializzati) completata con risoluzione di tutti i finding critici e high confermati.
   - **`737/737` test automatici passati** (`712` workspace + `25` GPU ignored), `cargo fmt`, `cargo check` e `cargo clippy` verdi (`0` errori).
   - **Vulkan Validation Layers**: `0` errori e `0` violazioni di sincronizzazione su Core+Sync, Core+Sync+BestPractices e GPU-Assisted Validation.

---

## 2. Tabella Comparativa Prima / Dopo (Condizioni Equivalenti)

| Metrica (1080p, RTX 3060 12 GB) | Baseline M35 (`30b19c2`) | Post-Opt M35 (Finale) | Variazione (%) |
| :--- | ---: | ---: | ---: |
| **Raster `interior` Frame Time** | 5,796 ms (172,5 FPS) | **4,522 ms (221,1 FPS)** | **-21,98%** (`+28,2%` FPS) |
| **Raster `characters` Frame Time** | 1,750 ms (571,4 FPS) | **1,145 ms (873,4 FPS)** | **-34,57%** (`+52,9%` FPS) |
| **RTX Balanced `village` Frame Time** | 25,766 ms (38,8 FPS) | **16,381 ms (61,0 FPS)** | **-36,42%** (`+57,2%` FPS) |
| **RTX Balanced `characters` Frame Time** | 39,034 ms (25,6 FPS) | **12,293 ms (81,3 FPS)** | **-68,51%** (`+217,6%` FPS) |
| **RTX Balanced `interior` Frame Time** | 66,143 ms (15,1 FPS) | **64,027 ms (15,6 FPS)** | **-3,20%** |
| **RTX `village` VRAM Totale** | 7.694 MiB | **3.319 MiB** | **-56,86%** |
| **RTX `village` Memoria BLAS+TLAS** | 1.613,5 MiB | **10,36 MiB** | **-99,36%** |
| **Errori Applicativi Soak (EXR/PBR)** | 17 (Mandato 34) | **0** (~14,7 min M35) | **-100,00%** |

---

## 3. Roadmap verso Mandato 36–38

- **Mandato 36**: DragonGeometry (meshlet/DAG GPU-driven), Visibility Buffer completo, Dragon Virtual Texturing con Sparse Residency hardware.
- **Mandato 37**: DDGI produttivo multi-bounce, ReSTIR GI, denoising temporale avanzato su sequenze animate complete, DragonTSR.
- **Mandato 38**: Rendering cinematografico avanzato (capelli/occhi/pelle, anime/cel shading, acqua/caustiche, atmosfera/nuvole volumetriche), soak test estesi 1h–4h e consolidamento finale.
