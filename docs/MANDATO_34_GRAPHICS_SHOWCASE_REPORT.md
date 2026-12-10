# Mandato 34 — Dragon Graphics Showcase & Camera Report (WS32, WS33)

- **Hardware**: NVIDIA GeForce RTX 3060 12 GB (`1920×1080` Raster + Hardware RTX Balanced)
- **Artifacts**: `docs/benchmarks/mandato34/showcase10/showcase_10_slices.json` + 19 PNG 1080p in `docs/benchmarks/mandato34/showcase10/slices/`
- **Asset Source**: Prevalentemente `D:\materiale-per-engine` (sola lettura, `USER_LOCAL / LICENSE_UNKNOWN`), integrato con asset CC0/Khronos/Poly Haven verificati (`Saved/ContentPacks/mandato32_cc0/`) dove la categoria non era presente nella directory utente (es. veicoli, vegetazione CC0, sfere PBR).
- **Status**: `VISUALLY_VERIFIED`

## 1. Le 10 Vertical Slice Renderizzate (1920×1080, RTX 3060)

| # | Vertical Slice | Provenienza Asset | Triangoli (Instanced) | Raster 1080p (ms / FPS) | RTX Balanced 1080p (ms / FPS) | VRAM Raster / RTX (MiB) |
|---:|---|---|---:|---:|---:|---:|
| 01 | `01_architectural_interior` | `USER_LOCAL` (`modernlivingroom.glb`) | 2,439,918 | 12.12 ms / 82.5 FPS | 64.12 ms / 15.6 FPS | 682 / 2648 |
| 02 | `02_automotive_studio` | CC0/Khronos (`ToyCar`, `CesiumMilkTruck`) + `USER_LOCAL` EXR | 112,560 | 9.36 ms / 106.9 FPS | 16.73 ms / 59.8 FPS | 799 / 909 |
| 03 | `03_character_portrait_studio` | `USER_LOCAL` (`fsb_operator`, `base_mesh`, `sword_08`, `bellapais` EXR) | 196,370 | 4.09 ms / 244.3 FPS | 16.16 ms / 61.9 FPS | 1674 / 3676 |
| 04 | `04_forest_and_nature` | `USER_LOCAL` (`Cozy Stone Village House`, `valley` EXR) + CC0 rocks/trunks | 15,146,324 | 7.90 ms / 126.6 FPS | 26.65 ms / 37.5 FPS | 1703 / 8308 |
| 05 | `05_urban_environment` | `USER_LOCAL` (`Cozy Stone Village House`, `docklands` EXR) + CC0 vehicles | 14,411,024 | 7.08 ms / 141.2 FPS | 22.34 ms / 44.8 FPS | 1947 / 8007 |
| 06 | `06_water_and_reflections` | `USER_LOCAL` (`sword_08`, `sundowner` EXR) + Khronos `DragonAttenuation` | 138,039 | 12.01 ms / 83.3 FPS | 17.13 ms / 58.4 FPS | 1625 / 1902 |
| 07 | `07_night_lighting_stress` | `USER_LOCAL` (`fsb_operator`, `base_mesh`, `aarfontein` EXR) + 8 luci | 193,326 | 4.66 ms / 214.8 FPS | 21.22 ms / 47.1 FPS | 2100 / 3846 |
| 08 | `08_massive_geometry_streaming` | `USER_LOCAL` (tutti i 5 GLB, >16.9M tris sorgenti) | 16,934,752 | 0.57 ms* | Skipped (vedi scale ladder) | 1899 / — |
| 09 | `09_anime_and_stylized` | `USER_LOCAL` (`base_mesh` cel-shaded, `sundowner` EXR) + Khronos `Fox` | 79,636 | 5.69 ms / 175.7 FPS | 12.99 ms / 77.0 FPS | 1817 / 2655 |
| 10 | `10_pbr_material_laboratory` | Griglia calibrazione 16 BRDF lobes + `USER_LOCAL` EXR | 12,301 | 10.78 ms / 92.7 FPS | 15.13 ms / 66.1 FPS | 1539 / 1539 |

*\*Nota onesta sulla Slice 08*: `08_massive_geometry_streaming` nel run `showcase10` ha avuto frustum culling quasi totale (`draw_calls: 1`) perché la griglia `4×4` aveva `cell = 3201.7 m` indotta dal bounding box della sky-sphere non potata di `modernlivingroom.glb`; la vera verifica di geometria densa visibile fino a decine di milioni di triangoli è misurata nella **Scale Ladder** (`scale_rtx3060`) e nella Slice 04 (`15.26M` triangoli effettivamente sottomessi a 126.6 FPS Raster / 37.5 FPS RTX).

## 2. Ispezione Visiva Diretta (Screenshot Verificati)
Sono stati ispezionati visivamente gli screenshot 1080p generati:
- **`10_pbr_material_laboratory_raster_1080p.png`**: tutte le 16 sfere (roughness sweep metallo/dielettrico, Clear Coat, Anisotropy spazzolata, Charlie Sheen, Thin-Film Iridescence, Refractive Glass Transmission, Pearl ClearCoat+Iridescence) mostrano risposta fisica distinta con riflessioni HDRI reali e ombre pulite.
- **`06_water_and_reflections_raster_1080p.png`**: riflessioni nitide dell'HDRI 4K sulla sfera cromata, rifrazione trasmissiva sul vetro e su `DragonAttenuation`, superficie acqua blu increspata.
- **`09_anime_and_stylized_raster_1080p.png`**: `base_mesh.glb` in cel-shading pulito e `Fox.glb` stilizzata con ombre nette.
- **`01_architectural_interior_raster_1080p.png`**: stanza moderna correttamente inquadrata (`2.12M` tris), parquet, divani, tendaggi; nota di trasparenza: il forno eredita il materiale magenta di fallback authoring presente nel file UE5 sorgente.
- **`04_forest_and_nature_rtx_1080p.png`**: casa in pietra da 15.26M triangoli con ombre e GI Hardware RTX, rocce CC0 e HDRI `valley`.

## 3. Demo Navigabile e Camera Cinematografica (WS33)
- L'esempio `dragon_graphics_ultimate` (`examples/dragon_graphics_ultimate/src/main.rs` e `mandato34.rs`) fornisce:
  - Modalità interattiva (free camera, orbit, cambio preset/scena/HDRI, exposure, screenshot lossless, HUD prestazionale disattivabile).
  - Modalità benchmark deterministica headless/offscreen (`--mandato34 baseline|showcase|pathtracer|scale|validate|soak`) con manifest JSON e hash riproducibili.
- **Nota**: i percorsi camera cinematografici spline multi-keyframe e la registrazione video automatica di sequenze animate restano `PARTIAL` (camera cut e orbit deterministico funzionanti; spline editor non ancora integrato nella GUI).
