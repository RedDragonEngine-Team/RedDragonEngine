# Mandato 35 — Asset Compatibility & Semantic Classification Report (WS01, WS03, WS31)

- **Status**: `LIVE_INTEGRATED` (inventario completo + regole di classificazione semantica verificate su 280 file reali; integrazione runtime Rust in `engine_assets` / `engine_render` completata in Fase A/G).

## 1. Risoluzione Radicale dei 17 Errori EXR del Mandato 34 (`WS03`)

### Causa nel Mandato 34
Durante `soak_15m` (M34), lo scanner HDRI selezionava ricorsivamente qualsiasi file `*.exr` sotto `D:\materiale-per-engine`. Nella sottocartella `Texture\Brick & Block\textures\` erano presenti **12 texture PBR in formato OpenEXR**:
- 6 normal map RGB 1:1 (`*_nor_gl_4k.exr`, `4096×4096`, canali `B:HALF, G:HALF, R:HALF`)
- 5 roughness map monocanale 1:1 (`herringbone_concrete_tile_03_rough_4k.exr`, `red_brick_floor_rough_4k.exr`, `mixed_brick_wall_rough_4k.exr`, `checkered_pavement_tiles_rough_4k.exr`, `stacked_brick_wall_rough_4k.exr`, `4096×4096`, canale `Y:HALF`)
- 1 roughness map RGB 1:1 (`japanese_stone_wall_rough_4k.exr`, `4096×4096`, `R/G/B:HALF`)

Le 5 mappe monocanale `Y:HALF` venivano passate a `load_hdri_environment`, generando l'errore applicativo `image does not contain non-deep rgb channels` (17 occorrenze su 82 tentativi randomici), mentre le normal map `4096×4096` rischiavano di essere interpretate come environment map!

### Architettura di Classificazione Semantica (`WS03`)
La classificazione combina **ispezione header/canali**, **aspect ratio**, **naming convention** e **percorso**, producendo `(AssetSemanticRole, ColorSpacePolicy, confidence: f32)`:

1. **`HDRI_Environment` (`LinearHDR`, `confidence >= 0.90`)**:
   - Formato `.hdr` oppure `.exr` con canali RGB (`R, G, B`), aspect ratio equirectangular `width / height ≈ 2.0` (`±5%`), e assenza di suffissi PBR texture (`_nor`, `_normal`, `_rough`, `_disp`, `_height`, `_ao`, `_metal`, `_diff`, `_albedo`, `_spec`, `_opacity`).
2. **`PBR_NormalMap_GL` / `PBR_NormalMap_DX` (`LinearData` — MAI sRGB!)**:
   - Qualsiasi formato (`.exr`, `.png`, `.jpg`) con token `_nor_gl`, `_normalgl`, `_nor_dx`, `_normaldx`, `_normal`, `_nrm`. Distingue automaticamente convenzione `+Y` (OpenGL) da `-Y` (DirectX, flip canale G in import/cooking).
3. **`PBR_Roughness` / `PBR_Metallic` / `PBR_AO` / `PBR_Height` / `PBR_Opacity` (`LinearData` — MAI sRGB!)**:
   - Qualsiasi `.exr` monocanale (`Y` o singolo canale `R`) o texture `.jpg`/`.png`/`.exr` con suffisso semantico corrispondente.
4. **`PBR_BaseColor` / `PBR_Emissive` (`sRGB` per LDR `.jpg`/`.png`, `LinearHDR` per `.exr`)**:
   - Suffissi `_color`, `_diff`, `_albedo`, `_basecolor`, `_emission`, `_emissive`.
5. **Override manuale e fallback sicuro**:
   - Se `confidence < 0.70` o caso ambiguo, la risorsa è marcata `AmbiguousDataTexture` (non viene MAI caricata automaticamente come HDRI ambientale e non causa mai crash o modifica ai file sorgente).

## 2. Matrice Onesta di Compatibilità per Formato (`D:\materiale-per-engine`)

| Formato | File Presenti | Livello di Supporto Reale in RedDragonEngine | Note Tecniche |
|---|---:|---|---|
| **`.glb` / `.gltf`** | 18 | **Supportato Nativamente** | Mesh, gerarchia nodi, instancing TRS, skinning rest-pose + LBS, MikkTSpace/tangenti esplicite, UV0/UV1, `KHR_materials_*`, e in M35 anche **`KHR_lights_punctual`** (`WS13`). |
| **`.exr` (RGB 2:1 HDRI)** | 18 | **Supportato Nativamente** | `hdri_studio.rs` + `env_ibl.rs` + DDC cache persistente. |
| **`.exr` (RGB / 1-ch `Y:HALF` PBR Data)** | 12 | **Supportato (Classificato + Decodifica Flat-Layer `exr` + DDC ORM Cooking)** | Classificato come texture PBR lineare (`WS03`) e decodificato in sola lettura tramite `decode_pbr_image_any_channels` con cache derivata in `Saved/DDC/mandato35_pbr_cooked/` (`WS32`). |
| **`.jpg` / `.png` (PBR 4K)** | 149 | **Supportato Nativamente** | Separazione rigorosa sRGB (BaseColor/Emissive) vs UNORM lineare (Normal/Roughness/Metallic/AO/Opacity) in Raster, RTX e Path Tracer (`WS09`). |
| **`.mtlx` (MaterialX XML)** | 19 | **Companion Metadata** | I 19 set ambientCG forniscono già le texture `.jpg` 4K auto-associate da `MaterialSetDiscovery` (`WS32`). |
| **`.blend` (Blender)** | 25 | **Conversione Esterna (Non supportato runtime)** | File sorgente Blender companion dei pacchetti texture Poly Haven / ambientCG; non viene dichiarato un parser `.blend` nativo. |
| **`.usdc` (USD Crate)** | 19 | **Non supportato runtime** | Companion USD di soli ~3 KB dei pacchetti texture ambientCG; non viene dichiarato supporto USD nativo. |
| **`.tres` (Godot)** | 19 | **Ignorato** | File di metadati per engine esterno. |
| **`.zip`** | 1 | **Archivio Companion** | Copia compressa di `Facade022B_4K-JPG`, già estratto nella stessa cartella. |
