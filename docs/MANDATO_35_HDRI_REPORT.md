# MANDATO 35 — HDRI Studio Advanced & Semantic EXR Classification Report (`WS03`, `WS14`)

## 1. Stato di Classificazione
- **Classificazione Semantica Automatica HDRI vs Texture EXR PBR (`WS03`)**: **`PRODUCTION_VERIFIED` / `GPU_VERIFIED`**
- **HDRI Studio Advanced, DDC Caching, Sun Extraction & 8 Preset Professionali (`WS14`)**: **`GPU_VERIFIED` / `VISUALLY_VERIFIED` / `EDITOR_READY`**
- **File principali**:
  - [`crates/engine_assets/src/semantic_classifier.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_assets/src/semantic_classifier.rs)
  - [`crates/engine_render/src/hdri_studio.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/hdri_studio.rs)
  - [`crates/engine_editor/src/dragon_graphics_studio.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_editor/src/dragon_graphics_studio.rs) (`HdriProfessionalPreset`, `apply_hdri_professional_preset`)
  - [`docs/benchmarks/mandato35/HDRI/hdri_studio_catalog_m35.json`](file:///c:/Users/Marco/RedDragonEngine/docs/benchmarks/mandato35/HDRI/hdri_studio_catalog_m35.json)

---

## 2. Risoluzione Radicale dei 17 Errori EXR del Mandato 34 (`WS03`)

Nel Mandato 34 la scansione basata sulla sola estensione `.exr` tentava di caricare come environment map tutte le `30` risorse `.exr` di `D:\materiale-per-engine`, incluse **`12` mappe PBR 4K quadrate (`4096×4096`)**, generando `17` errori applicativi durante il soak test.

In [`semantic_classifier.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_assets/src/semantic_classifier.rs), `classify_asset_file()` e `find_verified_hdri_files()` ispezionano in sola lettura l'header binario OpenEXR (`chlist`, `dataWindow`, aspect ratio `W/H`) combinandolo con naming convention, punteggio di confidenza (`0.0..1.0`) e registro di override manuale:
- **18 / 18 HDRI ambientali 4K (`4096×2048`, aspect `2:1`, 3 canali float)** classificati `HdriEnvironment` (`is_valid_hdri_environment() == true`).
- **12 / 12 mappe dati PBR 4K (`4096×4096`, aspect `1:1`)** escluse da HDRI Studio (`0` falsi positivi): **`6` `NormalMapGl`**, **`6` `Roughness`** (`5` monocanale `Y:HALF` + `1` RGB `japanese_stone_wall_rough_4k.exr`).

---

## 3. Consolidamento di HDRI Studio Advanced (`WS14`)

- **Decodifica, Downsampling Conservativo dell'Energia e Cache DDC (`hdri_studio.rs`)**:
  - `hdri_studio::decode_hdri_file` e `load_hdri_cached` decodificano `.exr` e `.hdr` sanitizzando campioni NaN/negativi, ridimensionano con integrale pesato per angolo solido $\sin\theta$ (`downsample_equirect`, evitando di sprecare VRAM con buffer 8K/16K non necessari per IBL/importance sampling) e serializzano su disco in `Saved/DDC/hdri/` (`HDRI_DDC_VERSION = 2`).
- **Separazione Contributi, Sun Extraction & Parità Cross-Renderer**:
  - Controlli separati per `hdri_rotation_deg`, `hdri_intensity`, `hdri_background_intensity`, `hdri_specular_intensity` e `hdri_diffuse_intensity`, estrazione automatica della direzione e potenza del sole (`SunExtraction`) e campionamento equirettangolare identico tra Raster, RTX (`RT_HDRI_TEXTURE_SLOT = 1023`) e CPU Path Tracer (`PtScene::load_hdri`).
- **8 Preset Fotometrici Professionali (`HdriProfessionalPreset` in `dragon_graphics_studio.rs`)**:
  - `ArchitecturalDaylight`, `Interior`, `StudioPortrait`, `AutomotiveStudio`, `Overcast`, `Sunset`, `Night`, `ProductPhotography` — applicabili live dall'editor tramite `apply_hdri_professional_preset`.
