# MANDATO 32 — Production Asset Acquisition Manifest (`WS02`)

**Machine-Readable SHA-256 Verified Manifest:** [`assets/manifests/mandato32_production_assets.json`](../assets/manifests/mandato32_production_assets.json)  
**Reproducible Acquisition Pipeline:** [`tools/fetch_mandato32_assets.ps1`](../tools/fetch_mandato32_assets.ps1)  
**Local Content Pack Cache (git-ignored via `.gitignore`):** `Saved/ContentPacks/mandato32_cc0/`

---

## 1. Asset Governance & Licensing Summary

To prevent gigabyte bloat in Git while guaranteeing 100% reproducibility and legal traceability, all third-party production assets are downloaded via `powershell -ExecutionPolicy Bypass -File tools/fetch_mandato32_assets.ps1` into `Saved/ContentPacks/mandato32_cc0/` and verified against SHA-256 checksums recorded in `assets/manifests/mandato32_production_assets.json`.

- **Total Verified Real-World Assets Acquired:** **`91`**
- **License Distribution:**
  - **Poly Haven (`CC0-1.0` Public Domain):** `75` assets (`41` 3D glTF models + `22` complete 2K PBR texture sets + `12` 2K Radiance `.hdr` environments)
  - **Khronos `glTF-Sample-Assets` (`CC0-1.0` / `CC-BY-4.0` / `CC-BY-NC-4.0-Sample`):** `16` GLB reference models (vehicles, rigged characters, portrait hero assets, and KHR BRDF/transmission/refraction diagnostic models)
- **Zero External Pre-Rendered Images or Non-Engine Renders:** Every screenshot in `docs/benchmarks/mandato32/` was rendered natively on the NVIDIA GeForce RTX 5060 Ti inside RedDragonEngine.

---

## 2. Category Breakdown vs `WS02` Requirements

| `WS02` Category | Acquired Count | Style Classification | Representative Assets | Source & License |
|---|---|---|---|---|
| **Complete 2K PBR Texture Sets (`Diffuse`, `nor_gl`, `arm`/`Rough`)** | **`22`** | `photorealistic` | `wood_floor`, `wood_planks`, `marble_01`, `concrete_floor_02`, `cobblestone_floor_05`, `red_brick`, `plastered_wall`, `painted_plaster_wall`, `corrugated_iron`, `rusty_metal_02`, `metal_plate`, `ceramic_roof_01`, `leather_red_02`, `fabric_pattern_07`, `asphalt_02`, `snow_02`, `sand_01`, `coast_sand_rocks_02`, `forest_ground_04`, `bark_brown_02`, `rock_wall_02`, `medieval_blocks_05` | Poly Haven (`CC0-1.0`) |
| **2K Radiance `.hdr` Environments** | **`12`** | `photorealistic` | `studio_small_09`, `brown_photostudio_02`, `modern_buildings_2`, `kloofendal_48d_partly_cloudy_puresky`, `venice_sunset`, `shanghai_bund`, `industrial_workshop_foundry`, `spruit_sunrise`, `snowy_park_01`, `mud_road_puresky`, `kiara_1_dawn`, `rogland_clear_night` | Poly Haven (`CC0-1.0`) |
| **Architectural & Furniture 3D glTF Models** | **`18`** | `photorealistic` / `diagnostic` | `Sofa_01`, `ArmChair_01`, `CoffeeTable_01`, `ClassicConsole_01`, `ClassicNightstand_01`, `Shelf_01`, `WoodenTable_01`, `WoodenChair_01`, `Ottoman_01`, `GreenChair_01`, `GothicCabinet_01`, `GothicBed_01`, `BarberShopChair_01`, `Television_01`, `Lantern_01`, `CoffeeCart_01`, `SheenChair`, `IridescenceLamp` | Poly Haven (`CC0-1.0`) & Khronos (`CC-BY-4.0`) |
| **Natural, Rocks & Vegetation 3D glTF Models** | **`17`** | `photorealistic` | `boulder_01`, `coast_rocks_01/02/03/05`, `coastal_cliff_01/02`, `coast_land_rocks_02`, `anthurium_botany_01`, `calathea_orbifolia_01`, `celandine_01`, `dandelion_01`, `crystalline_iceplant`, `dead_tree_trunk`, `dead_quiver_trunk`, `dead_quiver_branch_01`, `bark_debris_01` | Poly Haven (`CC0-1.0`) |
| **Detailed Vehicles** | **`2`** *(+1 404 noted)* | `photorealistic` / `stylized` | `ToyCar` (clearcoat metallic sports car + chrome + glass + wheels), `CesiumMilkTruck` (`Buggy.glb` returned HTTP 404 in `glTF-Binary` folder; documented honestly) | Khronos (`CC-BY-4.0`) |
| **Rigged Characters & Hero Portrait Accessories** | **`6`** | `photorealistic` / `stylized` / `technical` | `CesiumMan`, `RiggedFigure`, `BrainStem`, `Fox`, `DamagedHelmet`, `AntiqueCamera` (`FlightHelmet.glb` returned HTTP 404 in `glTF-Binary` folder; documented honestly) | Khronos (`CC0-1.0` / `CC-BY-4.0` / `CC-BY-NC-4.0-Sample`) |
| **Urban & Industrial Props** | **`8`** | `photorealistic` | `Barrel_01`, `Barrel_02`, `barrel_03`, `WetFloorSign_01`, `Drill_01`, `ammo_box`, `adjustable_wrench`, `antique_katana_01` | Poly Haven (`CC0-1.0`) |
| **Transparency, Refraction & BRDF Diagnostic Models** | **`6`** | `diagnostic` / `photorealistic` | `DragonAttenuation`, `GlassHurricaneCandleHolder`, `MosquitoInAmber`, `AnisotropyBarnLamp`, `ClearCoatTest`, `WaterBottle` | Khronos (`CC0-1.0` / `CC-BY-4.0`) |
