# MANDATO 41 — WS23 Real Asset Import & Look Development Report

**Cartella sorgente (read-only)**: `D:\materiale-per-engine`  
**Inventario reale**: `5.930` file (`20,21 GB`), documentato in [MANDATO_41_REAL_ASSET_AUDIT.json](file:///C:/Users/Marco/RedDragonEngine-M39/docs/MANDATO_41_REAL_ASSET_AUDIT.json).

## 1. Classificazione Asset Reali

- **20 file glTF/GLB renderizzabili** (ambienti completi, personaggio 83 MB, armi, prop industriali PBR):
  - `modernlivingroom.glb` — Appartamento moderno completamente arredato.
  - `Cozy Stone Village House.glb` — Casa architettonica complessa in pietra.
  - `fsb_operator.glb` (83,3 MB) — Personaggio ad alta densità poligonale con texture PBR.
  - `sword_08.glb` (4,53 MB), `mac10.glb` (0,79 MB) — Armi hard-surface PBR.
  - Prop industriali Megascans/raw GLB: `industrial_sawmill_control_panel_metal_rusty`, `industrial_railway_station_electrical_metal`, `industrial_miscellaneous_balustrade_panel_concrete_weathered`, `industrial_miscellaneous_military_crate_wood_old`, `industrial_sawmill_water_tank_plastic_weathered`, `industrial_miscellaneous_roof_tile_concrete_weathered`, `industrial_miscellaneous_scrap_block_concrete_weathered`, tavole legno weathered.
- **30 file HDRI EXR 4K** (`relax_inn_seaview_suite_4k.exr`, `german_town_street_4k.exr`, `docklands_02_4k.exr`, `hangar_interior_4k.exr`, `glasshouse_interior_4k.exr`, `metro_noord_4k.exr`, `sundowner_overlook_4k.exr`, ecc.).
- **5.468+ FBX**: in larga maggioranza clip di animazione Paragon retargeted (`Animazioni fab\ParagonAnimationsRetargetedToManny\...`) + alcuni rig/personaggi (`boy1.fbx`, `GalanMonster.fbx`).
- **Formati valutati senza riscrittura completa importer**: `26` `.blend`, `19` `.mtlx` (MaterialX — mappatura documentata in `ultimate_optics_m40.rs`), `19` `.usdc` (USD).

## 2. Protezione Asset Sorgenti
- **Zero file modificati, cancellati o sovrascritti** in `D:\materiale-per-engine` o `assets/`.
- Tutti gli import runtime passano attraverso `engine_assets::import_model_into_context` in sola lettura, con cache separata.
