# Mandato 35 — Complete User Asset Inventory (WS01, WS02)

- **Directory Sorgente**: `D:\materiale-per-engine` (**SOLA LETTURA VERIFICATA**)
- **Evidenza JSON Completa (con SHA-256 di tutti i 280 file)**: `docs/benchmarks/mandato35/AssetInventory/user_asset_inventory_m35.json`
- ** Confronto con Mandato 34**: da **11 file (1.28 GiB)** in M34 a **280 file (5.891 GiB)** in M35 (**+269 nuovi file!**)
- **Licenza Classificata**: `USER_LOCAL / LICENSE_UNKNOWN` (nessun asset copiato o committato in Git)
- **Status**: `PRODUCTION_VERIFIED`

## 1. Riepilogo Globale per Formato e Classe Semantica

- **Totale risorse**: **280 file** (`6,325,651,xxx` byte / **5.891 GiB**)
- **Distribuzione per estensione**: `.jpg` (124), `.exr` (30), `.blend` (25), `.png` (25), `.mtlx` (19), `.tres` (19), `.usdc` (19), `.glb` (18), `.zip` (1).
- **Material Set PBR 4K auto-scoperti**: **25 set completi** (19 set in `Texture PBR\` + 6 set in `Texture\Brick & Block\`).

## 2. Inventario Completo dei 18 Modelli 3D (`.glb`)

| Modello (relativo a `D:\materiale-per-engine\3d\Modelli 3d\`) | MiB | Mesh Uniche | Istanze Nodi | Triangoli Unici | Triangoli Istanziati | Mat / Tex (Max Dim) | Luci `KHR_lights_punctual` | Skin | Anomalie Rilevate | Nuovo in M35? |
|---|---:|---:|---:|---:|---:|---|---:|---:|---|---|
| `modernlivingroom.glb` | 241 | 1540 | 1575 | 2,051,890 | 2,439,918 | 156 / 106 (4K) | **1** | 0 | 8 magenta UE fallback, 34 nodi neg-scale, sky dome | M34 |
| `Cozy Stone Village House GLB\Cozy Stone Village House.glb` | 386 | 58 | 475 | 405,599 | **14,270,408** | 54 / 161 (4K) | **14** | 0 | Duplicazione istanze 35.2× | M34 |
| `fsb_operator.glb` | 83 | 41 | 41 | 114,266 | 114,266 | 13 / 34 (4K) | 0 | 27 | `KHR_materials_specular` | M34 |
| `base_mesh.glb` | 101 | 27 | 27 | 79,060 | 79,060 | 4 / 12 (4K) | 0 | 27 | Joint identity + IBM traslate (gestito) | M34 |
| `sword_08.glb` | 4 | 1 | 1 | 3,044 | 3,044 | 1 / 3 (4K) | 0 | 0 | — | M34 |
| `mac10.glb` | 0.8 | 5 | 5 | 12,791 | 12,791 | 5 / 0 | 0 | 5 | Materiali untextured factor-only | **NUOVO** |
| `industrial_miscellaneous_balustrade_panel_concrete_weathered_wlpncaf_raw.glb` | 191 | 1 | 1 | 1,000,116 | 1,000,116 | 1 / 3 (**8K**) | 0 | 0 | Scan 1M tris + 8K maps | **NUOVO** |
| `industrial_miscellaneous_military_crate_wood_old_03_wlkice0_raw.glb` | 149 | 1 | 1 | 1,000,160 | 1,000,160 | 1 / 3 (**8K**) | 0 | 0 | Scan 1M tris + 8K maps | **NUOVO** |
| `industrial_miscellaneous_plank_bar_wood_weathered_04_wcwibf1_raw.glb` | 157 | 1 | 1 | 999,996 | 999,996 | 1 / 3 (**8K**) | 0 | 0 | Scan 1M tris + 8K maps | **NUOVO** |
| `industrial_miscellaneous_plank_bar_wood_weathered_09_wcrmba0_raw.glb` | 149 | 1 | 1 | 999,996 | 999,996 | 1 / 3 (**8K**) | 0 | 0 | Scan 1M tris + 8K maps | **NUOVO** |
| `industrial_miscellaneous_plank_bar_wood_weathered_35_vixvac3_raw.glb` | 192 | 1 | 1 | 1,000,000 | 1,000,000 | 1 / 3 (**8K**) | 0 | 0 | Scan 1M tris + 8K maps | **NUOVO** |
| `industrial_miscellaneous_plank_bar_wood_weathered_36_vjcudit_raw.glb` | 134 | 1 | 1 | 1,000,606 | 1,000,606 | 1 / 3 (**8K**) | 0 | 0 | Scan 1M tris + 8K maps | **NUOVO** |
| `industrial_miscellaneous_plank_bar_wood_weathered_37_wmhhaaa_raw.glb` | 156 | 1 | 1 | 999,996 | 999,996 | 1 / 3 (**8K**) | 0 | 0 | Scan 1M tris + 8K maps | **NUOVO** |
| `industrial_miscellaneous_roof_tile_concrete_weathered_27_vkqueio_raw.glb` | 121 | 1 | 1 | 1,004,646 | 1,004,646 | 1 / 3 (**8K**) | 0 | 0 | Scan 1M tris + 8K maps | **NUOVO** |
| `industrial_miscellaneous_scrap_block_concrete_weathered_03_vlrqfhs_raw.glb` | 152 | 1 | 1 | 999,994 | 999,994 | 1 / 3 (**8K**) | 0 | 0 | Scan 1M tris + 8K maps | **NUOVO** |
| `industrial_railway_station_electrical_metal_small_01_xmviaiw_raw.glb` | 151 | 1 | 1 | 1,000,008 | 1,000,008 | 1 / 3 (**8K**) | 0 | 0 | Scan 1M tris + 8K maps | **NUOVO** |
| `industrial_sawmill_control_panel_metal_rusty_ybkidhl_raw.glb` | 165 | 1 | 1 | 999,999 | 999,999 | 1 / 3 (**8K**) | 0 | 0 | Scan 1M tris + 8K maps | **NUOVO** |
| `industrial_sawmill_water_tank_plastic_weathered_ybvqciw_raw.glb` | 194 | 1 | 1 | 1,000,000 | 1,000,000 | 1 / 3 (**8K**) | 0 | 0 | Scan 1M tris + 8K maps | **NUOVO** |

## 3. I 18 HDRI Ambientali 4K (`.exr`, 4096×2048 Equirectangular RGB)
- **Abandoned & Ruins (2)**: `bellapais_abbey_cloister_4k.exr`, `bellapais_abbey_ruins_4k.exr`
- **Coast & Water (2)**: `docklands_02_4k.exr`, `sundowner_overlook_4k.exr`
- **Desert & Arid (2)**: `aarfontein_dawn_4k.exr`, `valley_of_desolation_4k.exr`
- **Industrial (3 — NUOVI)**: `future_parking_4k.exr`, `hangar_interior_4k.exr`, `small_hangar_01_4k.exr`
- **Interiors (4 — NUOVI)**: `cowboy_town_saloon_4k.exr`, `glasshouse_interior_4k.exr`, `metro_noord_4k.exr`, `relax_inn_seaview_suite_4k.exr`
- **Streets & Town (5 — NUOVI)**: `cobblestone_parish_road_4k.exr`, `german_town_street_4k.exr`, `little_paris_eiffel_tower_4k.exr`, `modern_evening_street_4k.exr`, `pergola_walkway_4k.exr`

## 4. I 25 Material Set PBR 4K Auto-Scoperti
- **`Texture PBR\` (19 set 4K JPG)**: `Bricks104`, `ChristmasTreeOrnament018`, `ChristmasTreeOrnament021`, `Facade022B` (+ Emissive), `Facade024C` (+ Emissive), `Foil002`, `Ground054`, `Ground093C`, `ManholeCover011` (+ Opacity), `Marble012`, `Metal063`, `Metal064`, `Moss002`, `Road009C` (asfalto reale!), `Rock030`, `Rock064`, `Snow015`, `Wood066`, `Wood099`.
- **`Texture\Brick & Block\` (6 set 4K JPG + PNG Disp + EXR NormalGL + EXR Roughness)**: `checkered_pavement_tiles`, `herringbone_concrete_tile_03`, `japanese_stone_wall`, `mixed_brick_wall`, `red_brick_floor`, `stacked_brick_wall`.

## 5. Selezione Migliori Asset e Fallback per le 11 Categorie (`WS01` / `WS02`)

| # | Categoria | Asset Primari Selezionati | Stato Disponibilità / Fallback Esplicito (`WS02`) |
|---:|---|---|---|
| 1 | **Architettura** | `modernlivingroom.glb` + `Wood066`/`Marble012` + `relax_inn_seaview_suite_4k.exr` / `glasshouse_interior_4k.exr` | **ECCELLENTE (Asset utente reale)** |
| 2 | **Automotive / Product** | **Nessuna auto realistica in `D:\materiale-per-engine`** → Fallback `WS02`: Khronos `ToyCar.glb` + `CesiumMilkTruck.glb` + **Product Visualization Studio** con scan industriali metallici/plastici (`control_panel_metal_rusty`, `water_tank_plastic`), `ChristmasTreeOrnament018/021`, `Metal063/064`, sfere car-paint multilayer + `future_parking_4k.exr` / `small_hangar_01_4k.exr` | **FALLBACK DICHIARATO (`WS19`/`WS35`)**: non si dichiara fotorealismo automobilistico full-car; validato come Product & Multilayer Car-Paint Studio. |
| 3 | **Personaggi** | `fsb_operator.glb` (114K tris, 34 tex 4K) + `base_mesh.glb` (79K tris) + `sword_08.glb` + `mac10.glb` | **BUONO (Asset utente reali)** |
| 4 | **Anime e Stilizzato** | `base_mesh.glb` (cel-shaded) + Khronos `Fox.glb` (CC0 pack) | **PARZIALE (Fallback stilizzato su mesh realistica/low-poly, dichiarato)** |
| 5 | **Vegetazione** | `Cozy Stone Village House.glb` foliage + Poly Haven CC0 (`dead_tree_trunk`, `Moss002`, `Ground054`) | **PARZIALE (Nessun albero high-poly dedicato nella cartella utente; integrato con CC0 pack)** |
| 6 | **Ambiente Urbano** | `Cozy Stone Village House.glb` + `Road009C` (asfalto PBR 4K reale!) + `Facade022B`/`ManholeCover011`/`checkered_pavement_tiles` + `german_town_street_4k.exr` / `modern_evening_street_4k.exr` | **MOLTO BUONO** |
| 7 | **Ambiente Industriale** | **NUOVO!** `industrial_sawmill_control_panel_metal_rusty` + `electrical_metal_small_01` + `military_crate_wood_old_03` + `balustrade_panel_concrete` + `hangar_interior_4k.exr` | **ECCELLENTE (Scan fotogrammetrici 1M tris / 8K reali!)** |
| 8 | **Natura** | CC0 `boulder_01`, `coast_rocks_01`, `dead_tree_trunk` + `Rock030`/`Rock064`/`Moss002`/`Snow015` 4K + `valley_of_desolation_4k.exr` | **BUONO (Ibrido PBR 4K utente + mesh CC0)** |
| 9 | **Acqua** | Khronos `DragonAttenuation.glb` + `sword_08.glb` + piano acqua dielettrico + sfere vetro Beer-Lambert + `docklands_02_4k.exr` | **CALIBRAZIONE + ASSET IBRIDI** |
| 10 | **Materiali** | Tutti i 25 Material Set PBR 4K utente + griglia calibrazione 16 lobi BRDF/BTDF | **ECCELLENTE** |
| 11 | **Stress Test (RTX Memory & Instancing)** | `Cozy Stone Village House.glb` (`58` mesh uniche → `475` istanze, `14.27M` tris) + multi-istanza `1..10,000` + scan industriali da `1M` tris | **ECCELLENTE** |
