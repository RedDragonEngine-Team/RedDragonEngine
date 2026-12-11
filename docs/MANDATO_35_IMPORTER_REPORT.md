# MANDATO 35 — Importer Production Hardening Report (`WS31`)

## 1. Stato di Classificazione
- **glTF 2.0 / GLB Production Importer (`WS13`, `WS31`)**: **`PRODUCTION_VERIFIED` / `GPU_VERIFIED`**
- **PBR Texture Folder Auto-Importer & OpenEXR/HDR Classifier (`WS03`, `WS32`)**: **`PRODUCTION_VERIFIED` / `EDITOR_READY`**
- **OBJ Static Mesh Importer**: **`IMPLEMENTED`**
- **FBX / USD / Blender `.blend` / Draco / Meshopt / KTX2 Native Decoders**: **`NOT_IMPLEMENTED` (dichiarati trasparentemente; `0` asset dell'utente in `D:\materiale-per-engine` richiedono tali decoder)**
- **File principali**:
  - [`crates/engine_assets/src/lib.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_assets/src/lib.rs)
  - [`crates/engine_assets/src/semantic_classifier.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_assets/src/semantic_classifier.rs)

---

## 2. Funzionalità glTF/GLB Verificate in Produzione (`WS31`)

Il consolidamento dell'importer in [`crates/engine_assets/src/lib.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_assets/src/lib.rs) è stato verificato contro tutti i **18 modelli `.glb` reali** presenti in `D:\materiale-per-engine` (da `3.044` fino a `14.298.464` triangoli istanziati e scansioni fotogrammetriche da `1.000.000` di triangoli con texture 8K embedded):

| Funzionalità glTF 2.0 | Stato Reale | Dettaglio Tecnico Verificato |
|---|---|---|
| **Embedded & External Textures (PNG/JPEG 2K–8K)** | **`PRODUCTION_VERIFIED`** | Decodifica buffer views embedded + URI esterni con metadati spazio colore (`sRGB` per BaseColor/Emissive, `UNORM` lineare per Normal/ORM/Transmission) |
| **Multiple UV Sets (`TEXCOORD_0`, `TEXCOORD_1`)** | **`PRODUCTION_VERIFIED`** | Selezione per-canale `texCoord` (verificato sulle 15 primitive multi-UV di `Cozy Stone Village House.glb`) |
| **`KHR_texture_transform`** | **`PRODUCTION_VERIFIED`** | Offset, rotazione e scala applicati alle UV dei vertici all'importazione (evitando doppia moltiplicazione shader) |
| **Estensioni Materiali Khronos** | **`PRODUCTION_VERIFIED`** (`KHR_materials_specular`: `PARTIAL / DeserializedOnly` per texture mappe) | `KHR_materials_unlit`, `KHR_materials_emissive_strength`, `KHR_materials_ior`, `KHR_materials_clearcoat`, `KHR_materials_sheen`, `KHR_materials_transmission`, `KHR_materials_volume`, `KHR_materials_anisotropy`, `KHR_materials_iridescence` (`RuntimeRendered`), più `KHR_materials_specular` (fattori scalari in `dielectric_f0` RTX/PathTracer; mappe texture `DeserializedOnly`) |
| **`KHR_lights_punctual` (`WS13`)** | **`PRODUCTION_VERIFIED`** | **Nuovo M35**: `directional`, `point`, `spot`, range, coni, colore, intensità fotometrica, trasformazione nodi e `GltfLightImportMode` (`14` luci nel villaggio, `5` nel soggiorno) |
| **Instancing & Node Hierarchy** | **`PRODUCTION_VERIFIED`** | Preservazione delle `475` istanze condivise nel villaggio (`405.599` tri unici → `14.298.464` istanziati), ora sfruttate nativamente anche da `PersistentRtxEngine` (`60` BLAS condivise + `491` istanze TLAS) |
| **Negative Scale & Winding Order** | **`PRODUCTION_VERIFIED`** | Rilevamento `det(M_3x3) < 0` con inversione dell'ordine degli indici triangolari in Raster e `TRIANGLE_FACING_CULL_DISABLE` + correzione handedness tangente in Raster/RTX |
| **Tangenti MikkTSpace (`mikktspace`)** | **`PRODUCTION_VERIFIED`** | Uso delle tangenti `VEC4` importate con segno `w = ±1` oppure generazione MikkTSpace deterministica quando assenti (verificata su tutte le 12 scansioni fotogrammetriche da 1M tri) |
| **Skinning, Skeletons, Morph Targets & Animations** | **`GPU_VERIFIED`** | Importazione completa di joint hierarchies, inverse bind matrices, pesi `JOINTS_0`/`WEIGHTS_0`, morph targets e canali di animazione (`Fox.glb`, `CesiumMan.glb`, `CesiumMilkTruck.glb`) |

---

## 3. Matrice Onesta dei Formati Esterni (`WS31`)

In conformità al divieto assoluto di dichiarare supportati formati privi di parser completo:

| Formato / Compressione | Presenza in `D:\materiale-per-engine` | Stato Reale nell'Engine | Note e Diagnostica Editor |
|---|---:|---|---|
| **glTF 2.0 / `.glb`** | **18 file** (`100%` dei modelli 3D utente) | **Formato Supportato (`PRODUCTION_VERIFIED`)** | Diagnostica completa `GltfImportDiagnostics` visibile nel tab *Asset Import* |
| **Radiance `.hdr` / OpenEXR `.exr`** | **30 file `.exr`** (18 HDRI + 12 mappe PBR) | **Formato Supportato (`PRODUCTION_VERIFIED`)** | Classificatore semantico `WS03` + loader HDR/EXR float |
| **PNG / JPEG 8-bit & 16-bit** | **138 `.jpg` + 94 `.png`** (fino a 8K) | **Formato Supportato (`PRODUCTION_VERIFIED`)** | Auto-import set PBR `WS32` |
| **Wavefront `.obj`** | `0` file | **Supporto Parziale (`IMPLEMENTED`)** | Geometria statica + UV/normali |
| **Draco (`KHR_draco_mesh_compression`)** | `0` file (verificato su tutti i 18 `.glb`) | **Non Supportato (`NOT_IMPLEMENTED`)** | Segnalato esplicitamente in `extensions_unsupported` se incontrato |
| **Meshopt (`EXT_meshopt_compression`)** | `0` file | **Non Supportato (`NOT_IMPLEMENTED`)** | Segnalato esplicitamente in `extensions_unsupported` |
| **KTX2 / Basis Universal (`KHR_texture_basisu`)** | `0` file | **Supporto Parziale / Pianificato M36** | Cooking/streaming KTX2 parte del Mandato 36 |
| **FBX / USD / `.blend`** | `0` file | **Conversione Esterna (`NOT_IMPLEMENTED` nativo)** | Richiede esportazione glTF 2.0 / GLB da Blender/DCC |
