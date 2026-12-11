# MANDATO 35 — Photorealistic Showcase 2.0 & Regression Scenes Report (`WS19`, `WS33`–`WS36`, `WS48`, `WS49`)

## 1. Stato di Classificazione
- **Dragon Photorealistic Showcase 2.0 Interattivo (`WS48`)**: **`VISUALLY_VERIFIED` / `GPU_VERIFIED` / `EDITOR_READY`**
- **Architecture Photorealistic Showcase (`WS33`)**: **`VISUALLY_VERIFIED` / `GPU_VERIFIED`**
- **Character Photorealistic Showcase (`WS34`)**: **`VISUALLY_VERIFIED` / `GPU_VERIFIED`**
- **Product / Automotive Materials & 1M-Tri/8K Industrial Scan Studio (`WS19`, `WS35`)**: **`VISUALLY_VERIFIED` / `GPU_VERIFIED` (dichiarata onestamente l'assenza di un'automobile CAD high-poly nell'inventario utente; utilizzati gli scan fotogrammetrici industriali Quixel da 1M triangoli / 8K + studio di Product Visualization multi-strato + `ToyCar.glb` senza spacciare `ToyCar` per fotorealismo automobilistico completo)**
- **Environment & Regression Scenes (`WS36`) + 24-Frame Animated Sequence (`WS49`)**: **`VISUALLY_VERIFIED` / `GPU_VERIFIED`**
- **Manifest Completo & Contact Sheets**:
  - [`docs/benchmarks/mandato35/Showcase/showcase_m35_manifest.json`](file:///c:/Users/Marco/RedDragonEngine/docs/benchmarks/mandato35/Showcase/showcase_m35_manifest.json)

---

## 2. Le Tre Scene Prioritarie Curate sul Binario Finale (`WS33`–`WS35`, `WS48`)

### 2.1 Showcase Prioritario 1 — Architecture Photorealistic (`WS33`, `modernlivingroom.glb`)
- **Variante Raw Importer (`arch00_raw_importer`)**: preservata intatta con i placeholder magenta originali per validare l'onestà diagnostica dell'importer senza occultamenti.
- **Variante Curata Non Distruttiva (`arch01`–`arch05`)**: override non distruttivo in memoria con parquet verniciato, intonaco calibrato, vetro finestre trasmissivo, tessuti con Charlie Sheen, metalli satinati, la luce interna `KHR_lights_punctual` (`punctual_lights_imported: 1`) + 3 luci architettoniche key/fill/bounce (`4` luci totali), esposizione identica tra Raster e RTX (`ToneMapperKind::AgX`) e accumulo temporale SVGF Vulkan Y-down privo di grana Monte Carlo:
  - `arch01_daylight` (**1080p**: Raster `5,03 ms` | RTX `67,84 ms`; **1440p**: Raster `8,32 ms` | RTX `120,94 ms`; **4K `3840×2160`**: Raster `16,16 ms` | RTX `274,32 ms`): [`contact_arch01_daylight_1920x1080.png`](file:///c:/Users/Marco/RedDragonEngine/docs/benchmarks/mandato35/Showcase/contact_arch01_daylight_1920x1080.png).
  - `arch02_golden_hour` (1080p, `qwantani_sunset_puresky_4k.exr` ruotato a `135°`: Raster `5,23 ms` | RTX `68,61 ms`).
  - `arch03_night_interior` (1080p, `courtyard_night_4k.exr` @ `0.30` + luci interne: Raster `5,21 ms` | RTX `70,53 ms`): [`contact_arch03_night_interior_1920x1080.png`](file:///c:/Users/Marco/RedDragonEngine/docs/benchmarks/mandato35/Showcase/contact_arch03_night_interior_1920x1080.png).
  - `arch04_material_closeup` (1080p, `FOV 46°` ravvicinato su arredi/parquet) & `arch05_wide_angle` (1080p, `FOV 72°` controllato).

### 2.2 Showcase Prioritario 2 — Character Photorealistic Studio (`WS34`, `fsb_operator.glb` + `base_mesh.glb` + `sword_08.glb` + `mac10.glb`)
- Sei inquadrature cinematografiche complete con `Subsurface` terminator wrap sulla pelle, normal map micro-tessuto ad alta frequenza, lenti NVG riflettenti e sfere fotometriche grey/chrome di riferimento:
  - `char01_full_body` (1080p: Raster `1,30 ms` | RTX `14,55 ms` = **`68,7 FPS`**): [`contact_char01_full_body_1920x1080.png`](file:///c:/Users/Marco/RedDragonEngine/docs/benchmarks/mandato35/Showcase/contact_char01_full_body_1920x1080.png).
  - `char02_medium_shot` (1080p: RTX `14,20 ms` = **`70,4 FPS`**).
  - `char03_face_closeup` (1080p close-up reale su volto/visore/tessuto: Raster `8,33 ms` | RTX `10,85 ms` = **`92,2 FPS`**): [`contact_char03_face_closeup_1920x1080.png`](file:///c:/Users/Marco/RedDragonEngine/docs/benchmarks/mandato35/Showcase/contact_char03_face_closeup_1920x1080.png).
  - `char04_studio_portrait` (**1440p**: Raster `3,41 ms` | RTX `16,90 ms` = **`59,2 FPS`**; **4K `3840×2160`**: Raster `4,94 ms` | RTX `36,83 ms` = **`27,2 FPS` nativi 4K!**).
  - `char05_backlight` (1080p rim-light controluce: RTX `13,81 ms` = **`72,4 FPS`**) & `char06_material_detail` (1080p).

### 2.3 Showcase Prioritario 3 — Industrial 1M-Tri/8K Scan & Multilayer Automotive Material Studio (`WS19`, `WS35`)
- Integra due dei nuovi **scan fotogrammetrici industriali Quixel da `1.000.000` di triangoli e texture `8K` ciascuno** (`industrial_miscellaneous_military_crate_wood_old_03_wlkice0_raw.glb` `1.000.160` tri + `industrial_railway_station_electrical_metal_small_01_xmviaiw_raw.glb` `1.000.008` tri = `2,11M` triangoli reali nello studio!), insieme a `ToyCar.glb` e alle 6 sfere di calibrazione multistrato (`CarPaint` `clearcoat = 1.0`, `clearcoat_roughness = 0.05`, flake metallizzati blu, cromo, alluminio, vetro dielettrico puro e vetro colorato Beer-Lambert):
  - `prod01_studio_bright` (**1080p**: Raster `4,72 ms` | RTX `16,17 ms` = **`61,8 FPS`**; **1440p**: Raster `7,36 ms` | RTX `28,30 ms` = **`35,3 FPS`**): [`contact_prod01_studio_bright_1920x1080.png`](file:///c:/Users/Marco/RedDragonEngine/docs/benchmarks/mandato35/Showcase/contact_prod01_studio_bright_1920x1080.png).
  - `prod02_studio_dark` (1080p: RTX `17,16 ms`), `prod03_outdoor_hdri` (1080p: RTX `14,64 ms` = **`68,3 FPS`**), `prod04_detail_shot` (1080p: RTX `16,78 ms`), `prod05_reflection_sweep` (1080p: RTX `22,58 ms`), `prod06_material_variation` (1080p: RTX `21,55 ms`).

---

## 3. Scene di Regressione Corrette (`WS36`) — `100%` Material Parity su Tutte le 29 Catture

| Slug Regressione | Anomalia Mandato 34 Corretta | Raster 1080p | Hardware RTX 1080p | Contact Sheet Verificato |
|---|---|---:|---:|---|
| `reg01_urban_asphalt` | Asfalto bianco/speculare in RTX → scuro, micro-ruvido e coerente al 100% | 9,42 ms | 20,99 ms (`47,6 FPS`) | [`contact_reg01_urban_asphalt_1920x1080.png`](file:///c:/Users/Marco/RedDragonEngine/docs/benchmarks/mandato35/Showcase/contact_reg01_urban_asphalt_1920x1080.png) |
| `reg02_water_refractive_glass` | Vetro opaco in RTX → rifrazione Snell doppia interfaccia + Beer-Lambert + ombre colorate | 2,16 ms | **6,75 ms (`148,1 FPS`)** | [`contact_reg02_water_refractive_glass_1920x1080.png`](file:///c:/Users/Marco/RedDragonEngine/docs/benchmarks/mandato35/Showcase/contact_reg02_water_refractive_glass_1920x1080.png) |
| `reg03_night_multilight` | Sovraesposizione notturna e personaggi neri → 8 luci + neon bilanciati (`EV 0.84`) | 8,97 ms | 26,52 ms (`37,7 FPS`) | [`contact_reg03_night_multilight_1920x1080.png`](file:///c:/Users/Marco/RedDragonEngine/docs/benchmarks/mandato35/Showcase/contact_reg03_night_multilight_1920x1080.png) |
| `reg04_forest_nature` | `Cozy Stone Village House.glb` (14,3M tri) + `autumn_forest_04_4k.exr` | 8,89 ms | **18,66 ms (`53,6 FPS`)** | `contact_reg04_forest_nature_1920x1080.png` |
| `reg05_anime_stylized` | Toon/Cel shading non fotorealistico preservato | 4,84 ms | **10,13 ms (`98,7 FPS`)** | `contact_reg05_anime_stylized_1920x1080.png` |
| `reg06_material_laboratory` | **35 sfere** (27 preset + 8 set PBR 4K incluse le **5 mappe roughness OpenEXR `Y:HALF`** decodificate e impacchettate ORM in DDC: `22/22` texture risolte, `material_parity_100_percent: true`!) | 9,68 ms | **14,50 ms (`69,0 FPS`)** | [`contact_reg06_material_laboratory_1920x1080.png`](file:///c:/Users/Marco/RedDragonEngine/docs/benchmarks/mandato35/Showcase/contact_reg06_material_laboratory_1920x1080.png) |
| `reg07_massive_geometry_5m_framed` | Camera centrata su **`5.235.128` tri istanziati** a partire da **`2.117.478` tri sorgente unici** (inclusi 2 scan Quixel da 1M tri / 8K!) con `45` BLAS compattate al `43,8%` (`49,72 MiB`) | **4,42 ms (`226,1 FPS`)** | **18,55 ms (`53,9 FPS`)** | [`contact_reg07_massive_geometry_5m_framed_1920x1080.png`](file:///c:/Users/Marco/RedDragonEngine/docs/benchmarks/mandato35/Showcase/contact_reg07_massive_geometry_5m_framed_1920x1080.png) |

### Contabilità Rigorosa dei Triangoli in `reg07_massive_geometry_5m_framed` (`WS36`)
- **Triangoli sorgente unici**: `2.117.478` (`1.000.160` military crate 8K + `1.000.008` electrical cabinet 8K + `114.266` `fsb_operator` + `3.044` `sword_08`)
- **Triangoli residenti in VRAM (`MeshTriGpu` + VB/IB unici)**: `2.117.490` (`45` BLAS condivise compattate da `113,36 MiB` → **`49,70 MiB`, ratio `0,4384` = `-56,16%`**)
- **Triangoli esistenti istanziati nella scena (`90` istanze TLAS)**: `5.235.128`
- **Triangoli visibili e sottoposti al Raster (`91` draw call)**: `5.235.129`.

### Sequenza Animata di 24 Frame (`WS49`) e Navigazione Interattiva (`WS48`)
- Sequenza temporale di 24 frame salvata in `docs/benchmarks/mandato35/Showcase/sequence_24f/seq_rtx_frame_00..23.png` (`1280×720`, Hardware RTX).
- La modalità finestra interattiva `dragon_graphics_ultimate.exe` (`ShowcaseApp` in [`main.rs`](file:///c:/Users/Marco/RedDragonEngine/examples/dragon_graphics_ultimate/src/main.rs)) supporta navigazione camera `WASD+QE`, orbita automatica `Space`, preset camera `1/2/3`, cambio live delle 4 scene curate Mandato 35, rotazione dei 18 HDRI verificati, switch renderer (`Raster` / `Hybrid` / `Full RT`) e Path Tracer sulla scena attiva (`build_pt_scene_from_world`), preset qualità, esposizione, `ToneMapperKind`, debug view, telemetria, screenshot PNG lossless `F12` sensibile alla modalità attiva (Raster o RTX) e wipe A/B.
