# Mandato 35 — Pre-Modification Reproducible Baseline Report (WS04)

- **Commit Baseline**: `30b19c2` (`HEAD` finale del Mandato 34, zero modifiche al codice Rust del renderer)
- **Binario Riproducibile Salvato**: `Saved/Tools/m35_baseline_30b19c2.exe` (`15.03 MB`, `SHA-256: A3224E68E123A56168AEC131022CA7BD9D81AD929D21E81A6FD3FA50C75DAC9D`)
- **Artefatti Completi**: `docs/benchmarks/mandato35/Baseline/benchmark_matrix.csv`, `docs/benchmarks/mandato35/Baseline/benchmark_matrix.json`, screenshot lossless in `docs/benchmarks/mandato35/Baseline/screens/`
- **Hardware**: NVIDIA GeForce RTX 3060 12 GB (`driver 610.88`, Vulkan `1.4.341`), Intel Core i7-8700K, 32 GB RAM
- **Configurazione Qualità**: `GraphicsProfileKind::High`, `ToneMapperKind::AgX`, `exposure = 1.05`, `FOV = 60.0°` (verticale), Validation Layers **OFF**.
- **Status**: `GPU_VERIFIED`

## 1. Tabella Sintetica Baseline Pre-Modifica (`30b19c2`)

| Scena (Triangoli Sottomessi) | Modalità | Risoluzione (Interna) | Avg GPU ms | P50 / P95 / P99 ms | Avg FPS (1% / 0.1% Low) | Draw Call | VRAM `DEVICE_LOCAL` (MiB) | Contaminated |
|---|---|---|---:|---:|---:|---:|---:|---|
| **`interior`** (`2.12M`–`2.44M`) | Raster Offscreen | 1920×1080 | 5.796 | 5.782 / 6.381 / 6.445 | 172.5 (149.5 / 144.3) | 1581 | 675 | `true` |
| `interior` | Raster Offscreen | 2560×1440 | 9.314 | 9.250 / 9.801 / 9.907 | 107.4 (100.7 / 100.5) | 1581 | 675 | `true` |
| `interior` | Raster Offscreen | 3840×2160 | 19.572 | 19.435 / 20.734 / 21.091 | 51.1 (47.3 / 47.2) | 1581 | 675 | `true` |
| `interior` | RTX Balanced | 1920×1080 | 66.143 | 65.496 / 69.466 / 74.125 | 15.1 (13.5 / 13.5) | 0 | 2642 | `true` |
| `interior` | TSR Balanced | 2560×1440 (`1485×835`) | 16.780 | 16.710 / 17.428 / 17.927 | 59.6 (55.8 / 55.8) | 0 | 2642 | `true` |
| **`village`** (`15.15M` instanced) | Raster Runtime GPU | 1920×1080 | 7.885 | 7.684 / 9.206 / 9.496 | 126.8 (101.9 / 99.6) | 70 | **1441** | `false` |
| `village` | Raster Offscreen | 1920×1080 | 7.408 | 7.291 / 8.107 / 8.364 | 135.0 (118.1 / 116.6) | 495 | **1413** | `false` |
| `village` | Raster Offscreen | 3840×2160 | 16.128 | 16.096 / 16.621 / 16.784 | 62.0 (59.2 / 58.9) | 495 | **1413** | `false` |
| `village` | **RTX Balanced** | 1920×1080 | **25.766** | 25.704 / 26.703 / 27.893 | **38.8** (35.9 / 35.9) | 0 | **7694** | `false` |
| `village` | TSR Performance | 2560×1440 (`1280×720`) | 7.258 | 7.205 / 7.699 / 7.826 | 137.8 (127.8 / 127.8) | 0 | **7694** | `false` |
| **`characters`** (`197.9K`) | Raster Offscreen | 1920×1080 | 1.750 | 1.611 / 2.586 / 2.615 | 571.3 (370.1 / 358.5) | 74 | 1662 | `false` |
| `characters` | Raster Offscreen | 3840×2160 | 5.972 | 5.768 / 6.915 / 7.033 | 167.5 (142.1 / 142.0) | 74 | 1662 | `false` |
| `characters` | RTX Balanced | 1920×1080 | 39.034 | 38.901 / 40.347 / 40.671 | 25.6 (24.6 / 24.6) | 0 | 3664 | `false` |
| `characters` | TSR Balanced | 2560×1440 (`1485×835`) | 14.975 | 15.081 / 15.474 / 15.637 | 66.8 (64.0 / 64.0) | 0 | 3664 | `false` |

## 2. Evidenze Chiave da Confrontare in Fase I (`Post-Opt`)

1. **Gap VRAM Geometria RTX (`village`)**: `1413 MiB` in Raster vs **`7694 MiB`** in RTX (`+6281 MiB` di overhead RTX causato dal flattening di `15.15M` triangoli in `ProdTriGpu` 240 B/tri + `vbuf` 36 B/tri + BLAS non compatta + texture RTX RGBA8 non compresse).
2. **Costo Raster `SCENE_WGSL`**: `interior` 1080p offscreen a `5.796 ms` (`4K: 19.572 ms`) e `village` runtime GPU 1080p a `7.885 ms` — baseline di riferimento per misurare il recupero di `WS11` (Shader Specialization & eliminazione degli `OpSelect` eager).
3. **Baseline Visiva & Parità (da M34 `pathtracer_ref` / `showcase10` su `30b19c2`)**:
   - `rtx_vs_pt256`: `PSNR = 14.08 dB`, `SSIM = 0.4641` (inficiato dal bug `fov_deg: 45.0` vs `60.0°` in `build_pt_scene_from_world`).
   - `05_urban_environment_rtx_1080p.png`: asfalto e marciapiede bianchi/riflettenti per overflow dei 126 slot bindless RTX.
   - `06_water_and_reflections_rtx_1080p.png` & `10_pbr_material_laboratory_rtx_1080p.png`: sfere/drago in vetro opachi grigio-bianchi per assenza di exit-refraction in `trace_secondary`.
