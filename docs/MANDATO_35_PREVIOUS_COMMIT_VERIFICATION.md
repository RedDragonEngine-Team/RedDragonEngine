# Mandato 35 — Previous Commit & Integrity Verification (WS00)

- **Data verifica**: 2026-12-10
- **Branch corrente**: `main`
- **Repository**: `c:\Users\Marco\RedDragonEngine`
- **Status**: `PRODUCTION_VERIFIED`

## 1. Verifica dei Commit del Mandato 34

Tutti e tre i commit locali richiesti dal Mandato 35 (`WS00`) sono presenti, integri e verificati su `main`:

| Commit | Messaggio | Stato |
|---|---|---|
| `52434d0` | `Mandato 34 Fase A + WS21/WS22/WS25/WS26/WS27: RTX 3060 baseline, EXR HDRI Studio + live Raster IBL, glTF instancing/rest-pose, VRAM leak fix & VK_EXT_debug_utils validation` | **VERIFIED** |
| `c2fcdcd` | `Mandato 34 (Commit 2): Live PBR BRDFs, RTX O(1) signature/descriptor cache, zero-warn VVL, VRAM tiers, live Editor Studio, 10 Showcases & PathTracer validation` | **VERIFIED** |
| `30b19c2` | `Mandato 34 (Commit 3): WS42 audit fixes (UAF, drain_deferred, shader NaN/energy, KHR_materials_unlit, bidirectional Studio sync), post-opt/scale/15m-soak results, 691/691 tests & all 30/30 reports` | **VERIFIED (`HEAD` iniziale M35)** |

Nessun `git push` è stato effettuato; il working tree all'avvio del Mandato 35 contiene esclusivamente artefatti locali non tracciati preesistenti (`Saved/DragonVault/`, PNG showcase M34 esclusi da `.gitignore`).

## 2. Distinzione Rigorosa: Live Runtime vs Esempi/Scaffold (Audit Post-M34)

Come richiesto da `WS00`, nessuna etichetta del Mandato 34 viene assunta acriticamente come sinonimo di completezza totale:

| Sottosistema | Stato reale all'ingresso di M35 | Gap concreti da colmare in M35 |
|---|---|---|
| **HDRI Studio & OpenEXR** | Live in Raster, RTX ed Editor (`hdri_studio.rs`, `env_ibl.rs`) | Lo scanner ricorsivo trattava tutti i `.exr` come HDRI (17 errori su mappe roughness/normal `.exr` nel soak M34 → `WS03`); risoluzione sfondo/IBL unificata (`WS14`). |
| **Camera & Scene Parity (Raster / RTX / Path Tracer)** | Ciascun percorso costruisce proiezione/raggi in modo semi-indipendente | Disallineamento FOV/composizione/griglia tra Path Tracer e Raster/RTX nel riferimento M34 (`WS05`, `WS06`, `WS27`). |
| **DragonMaterial & Color Space** | 6 nuovi lobi PBR live in `SCENE_WGSL` | Divergenze Raster vs RTX (es. asfalto urbano bianco/riflettente e vetro opaco in RTX → `WS07`, `WS16`, `WS17`); normal map e tangent space non uniformi in RTX (`WS10`); overhead Raster 10–18% per valutazione non specializzata (`WS11`). |
| **`PersistentRtxEngine` (BLAS/TLAS)** | Singola BLAS con triangoli istanziati appiattiti in `ProdTriGpu` | Duplicazione geometria RTX (~5.2 GB su `Cozy Stone Village House.glb`, 7.77 GiB VRAM totale vs 1.69 GiB Raster) → necessari **BLAS condivisi per-mesh + TLAS multi-istanza + BLAS compaction + incremental updates** (`WS20`–`WS26`). |
| **glTF Importer (`KHR_lights_punctual` & PBR Sets)** | `preserve_instancing`, `bake_skinned_rest_pose`, `KHR_materials_unlit` live | `KHR_lights_punctual` non ancora istanziata (14 luci in `Cozy Stone Village House.glb`, 1 in `modernlivingroom.glb` → `WS13`); auto-import directory PBR (`WS32`) non ancora esposto. |
| **Sottosistemi differiti a M36–M38** | `DragonGeometry` meshlet DAG, `Visibility Buffer`, `Sparse VT`, `DDGI`, `ReSTIR` sono `PARTIAL` o `SCAFFOLD_ONLY` | Restano fuori dal completamento pieno di M35 (predisponiamo fondamenta pulite in `WS50` senza gonfiarne lo stato). |
