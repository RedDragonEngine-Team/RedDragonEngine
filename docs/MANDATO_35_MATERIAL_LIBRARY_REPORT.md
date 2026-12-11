# MANDATO 35 — Professional Material Library & PBR Auto-Import Report (`WS18`, `WS32`)

## 1. Stato di Classificazione
- **Libreria Professionale `ProfessionalMaterialPreset` (27 Preset Distributable) (`WS18`)**: **`GPU_VERIFIED` / `VISUALLY_VERIFIED` / `EDITOR_READY`**
- **Auto-Import Read-Only di Set Materiali PBR Esterni + DDC ORM / `Y:HALF` EXR Cooking (`WS32`)**: **`GPU_VERIFIED` / `EDITOR_READY` / `PRODUCTION_VERIFIED`**
- **File principali**:
  - [`crates/engine_core/src/material.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_core/src/material.rs) (`ProfessionalMaterialPreset`, linee 2530–2760)
  - [`crates/engine_assets/src/semantic_classifier.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_assets/src/semantic_classifier.rs) (`DiscoveredPbrMaterialSet`, `decode_pbr_image_any_channels`)
  - [`docs/benchmarks/mandato35/Materials/material_catalog_m35.json`](file:///c:/Users/Marco/RedDragonEngine/docs/benchmarks/mandato35/Materials/material_catalog_m35.json)

---

## 2. I 27 Preset Materiali Professionali (`WS18`)

Tutti i 27 preset di `ProfessionalMaterialPreset::ALL` in [`crates/engine_core/src/material.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_core/src/material.rs) sono marcati `pbr_ext.is_user_local_asset = false` (liberamente distribuibili) e usano fattori colore lineari (`linear_color_factors = true`):

| # | Variante Enum (`ProfessionalMaterialPreset`) | Slug | Parametri Esatti nel Codice (`material.rs`) |
|---:|---|---|---|
| 1 | `NaturalWood` | `pro_natural_wood` | `base [0.34, 0.20, 0.10]`, `rough 0.62`, `IOR 1.53` |
| 2 | `Parquet` | `pro_parquet` | `base [0.42, 0.25, 0.12]`, `rough 0.34`, `ClearCoat 0.45` (`cc_rough 0.14`) |
| 3 | `Marble` | `pro_marble` | `base [0.76, 0.75, 0.72]`, `rough 0.18`, `IOR 1.49` |
| 4 | `Granite` | `pro_granite` | `base [0.28, 0.28, 0.30]`, `rough 0.42`, `IOR 1.54` |
| 5 | `Concrete` | `pro_concrete` | `base [0.38, 0.39, 0.40]`, `rough 0.84`, `IOR 1.52` |
| 6 | `Bricks` | `pro_bricks` | `base [0.36, 0.12, 0.08]`, `rough 0.82` |
| 7 | `Stone` | `pro_stone` | `base [0.32, 0.31, 0.29]`, `rough 0.78` |
| 8 | `Plaster` | `pro_plaster` | `base [0.78, 0.77, 0.74]`, `rough 0.88` |
| 9 | `Ceramic` | `pro_ceramic` | `base [0.84, 0.82, 0.78]`, `rough 0.14`, `IOR 1.54` |
| 10 | `Fabric` | `pro_fabric` | `base [0.24, 0.28, 0.36]`, `rough 0.86`, `sheen [0.35, 0.38, 0.44]` (`0.60`) |
| 11 | `Velvet` | `pro_velvet` | `base [0.28, 0.05, 0.14]`, `rough 0.78`, `sheen [0.75, 0.28, 0.45]` (`0.35`) |
| 12 | `Leather` | `pro_leather` | `base [0.18, 0.09, 0.05]`, `rough 0.48`, `IOR 1.46` |
| 13 | `Rubber` | `pro_rubber` | `base [0.04, 0.04, 0.045]`, `rough 0.72`, `IOR 1.52` |
| 14 | `Plastic` | `pro_plastic` | `base [0.72, 0.12, 0.10]`, `rough 0.26`, `IOR 1.46` |
| 15 | `Aluminum` | `pro_aluminum` | `metallic 1.0`, `base [0.91, 0.92, 0.92]`, `rough 0.24` |
| 16 | `Steel` | `pro_steel` | `metallic 1.0`, `base [0.56, 0.57, 0.58]`, `rough 0.28` |
| 17 | `Chrome` | `pro_chrome` | `metallic 1.0`, `base [0.95, 0.95, 0.96]`, `rough 0.045` |
| 18 | `Copper` | `pro_copper` | `metallic 1.0`, `base [0.955, 0.638, 0.538]`, `rough 0.18` |
| 19 | `Gold` | `pro_gold` | `metallic 1.0`, `base [1.000, 0.766, 0.336]`, `rough 0.14` |
| 20 | `BrushedMetal` | `pro_brushed_metal` | `metallic 1.0`, `base [0.76, 0.77, 0.79]`, `rough 0.30`, `anisotropy 0.78` |
| 21 | `CarPaint` | `pro_car_paint` | `metallic 0.65`, `base [0.48, 0.03, 0.05]`, `rough 0.26`, `ClearCoat 1.0` (`cc_rough 0.05`) |
| 22 | `ClearGlass` | `pro_clear_glass` | `Translucent`, `transmission 0.94`, `IOR 1.52`, `rough 0.045`, `thickness 0.02 m` |
| 23 | `ColoredGlass` | `pro_colored_glass` | `Translucent`, `transmission 0.90`, `IOR 1.53`, Beer-Lambert `[0.12, 0.72, 0.50]` @ `0.18 m` |
| 24 | `Water` | `pro_water` | `Translucent`, `transmission 0.92`, `IOR 1.333`, Beer-Lambert `[0.18, 0.62, 0.76]` @ `2.5 m` |
| 25 | `Foliage` | `pro_foliage` | `TwoSidedFoliage`, `double_sided = true`, `base [0.16, 0.34, 0.10]`, `rough 0.64` |
| 26 | `EmissivePanel` | `pro_emissive_panel` | `emissive` HDR lineare calibrato |
| 27 | `AnimeStylized` | `pro_anime_stylized` | `ToonCel` stilizzato non-fotorealistico |

---

## 3. Auto-Import Read-Only e Cooking DDC dei Set Materiali PBR (`WS32`)

`discover_pbr_material_sets(root)` in [`semantic_classifier.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_assets/src/semantic_classifier.rs) popola `DiscoveredPbrMaterialSet` (`base_color`, `normal_gl`, `normal_dx`, `roughness`, `metallic`, `ambient_occlusion`, `displacement`, `opacity`, `emissive`, `packed_orm`, `packed_rma`) con `m.pbr_ext.is_user_local_asset = true` e **zero scritture su `D:\materiale-per-engine`**.

`DiscoveredPbrMaterialSet::to_material()` salva tutti gli artefatti derivati esclusivamente in `Saved/DDC/mandato35_pbr_cooked/` (escluso da Git):
- **Decodifica OpenEXR monocanale (`Y:HALF` / `Y:FLOAT`) e RGB**: `decode_pbr_image_any_channels` usa il fallback flat-layer `exr::prelude::read_first_flat_layer_from_file`, decodificando anche le 5 mappe roughness `.exr` monocanale `Y:HALF` di Poly Haven (`herringbone_concrete_tile_03`, `red_brick_floor`, `mixed_brick_wall`, `checkered_pavement_tiles`, `stacked_brick_wall`) oltre a `japanese_stone_wall_rough_4k.exr` (RGB).
- **Packing ORM e Swizzle RMA**: impacchetta mappe separate `(ambient_occlusion, roughness, metallic)` — o riordina `packed_rma` (`R=Rough, G=Metal, B=AO`) — nel layout glTF `ORM` (`R=AO, G=Roughness, B=Metallic`), impedendo che una roughness in scala di grigi alteri il canale metallico su set misti come `Facade022B`, `Metal063` o `ManholeCover011`.
- **Opacity Cutout & Normal DX→GL**: compone `opacity` separata nel canale alpha di `base_color` per materiali `Masked` e inverte il canale verde `G = 255 - G` quando è disponibile solo `normal_dx`.
