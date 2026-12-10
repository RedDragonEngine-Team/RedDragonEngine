# MANDATO 32 — DragonGraphics Production Showcase Suite Report (`WS21`)

**Machine-Readable Showcase Manifest (All 12 Environments, 54 PNG Captures):** [`docs/benchmarks/mandato32/mandato32_production_showcases.json`](benchmarks/mandato32/mandato32_production_showcases.json)  
**Rendered Gallery Directory:** [`docs/benchmarks/mandato32/showcases/`](benchmarks/mandato32/showcases/)  
**Single-Command Launcher:** `cargo run --release -p dragon_graphics_ultimate --offline -- --showcase-mandato32`

---

## 1. Separation from Technical Test Suite

All legacy procedural/primitive scenes from Mandati 21–31 remain preserved intact inside [`examples/dragon_graphics_ultimate/src/main.rs`](../examples/dragon_graphics_ultimate/src/main.rs) as the **Technical Test Suite**.  
The new **DragonGraphics Production Showcase Suite** lives cleanly in [`examples/dragon_graphics_ultimate/src/production_slices.rs`](../examples/dragon_graphics_ultimate/src/production_slices.rs), builds standard `World` entities/lights/materials using the engine's ordinary renderer (zero showcase-only special renderer!), and captures **3 camera viewpoints (`hero`, `closeup`, `overview`)** per environment.

---

## 2. All 12 Real-Asset Production Showcases

| # | Showcase Environment | Real CC0 / Khronos 3D Assets & 2K PBR Textures Used | Hero RTX 1080p Capture |
|---|---|---|---|
| **1** | **Modern Photorealistic Furnished Apartment** | `Sofa_01`, `ArmChair_01`, `CoffeeTable_01`, `ClassicConsole_01`, `Shelf_01`, `anthurium_botany_01`, `GlassHurricaneCandleHolder`, `IridescenceLamp`, `Lantern_01` + 2K `wood_floor`, `red_brick`, `plastered_wall` (`151,925` tris) | [`01_apartment_hero_rtx_1080p.png`](benchmarks/mandato32/showcases/01_apartment_hero_rtx_1080p.png) |
| **2** | **Detailed Mediterranean Urban Street** | `WoodenTable_01`, `WoodenChair_01`, `Lantern_01`, `anthurium_botany_01`, `Barrel_01`, `CesiumMilkTruck` + 2K `cobblestone_floor_05`, `painted_plaster_wall`, `red_brick`, `ceramic_roof_01` | [`02_mediterranean_street_hero_rtx_1080p.png`](benchmarks/mandato32/showcases/02_mediterranean_street_hero_rtx_1080p.png) |
| **3** | **Rainy Neon Night City** | `ToyCar`, `CesiumMilkTruck`, `WetFloorSign_01`, `Barrel_02`, emissive neon signs + 2K `asphalt_wet`, `red_brick`, `corrugated_iron` | [`03_rainy_night_city_hero_rtx_1080p.png`](benchmarks/mandato32/showcases/03_rainy_night_city_hero_rtx_1080p.png) |
| **4** | **Industrial Steel Hangar & Workshop** | `CesiumMilkTruck`, `Barrel_01/02/03`, `ammo_box`, `Drill_01`, `WetFloorSign_01` + 2K `concrete_floor_02`, `corrugated_iron`, `metal_plate`, `rusty_metal_02` | [`04_industrial_hangar_hero_rtx_1080p.png`](benchmarks/mandato32/showcases/04_industrial_hangar_hero_rtx_1080p.png) |
| **5** | **Temperate Forest, Boulders & River** | `boulder_01`, `coast_rocks_01`, `dead_tree_trunk`, `dead_quiver_trunk`, `anthurium_botany_01`, `calathea_orbifolia_01`, `Fox` + 2K `forest_ground_04` | [`05_forest_river_hero_rtx_1080p.png`](benchmarks/mandato32/showcases/05_forest_river_hero_rtx_1080p.png) |
| **6** | **Mediterranean Rocky Coastline** | `coastal_cliff_01`, `coast_rocks_02/03/05` + 2K `coast_sand_rocks_02` + ocean water | [`06_mediterranean_coast_hero_rtx_1080p.png`](benchmarks/mandato32/showcases/06_mediterranean_coast_hero_rtx_1080p.png) |
| **7** | **Stormy Multi-Cascade FFT Ocean & Cliffs** | `coastal_cliff_02`, `coast_rocks_05`, `Barrel_01` + stormy ocean & beacon lighting | [`07_stormy_ocean_hero_rtx_1080p.png`](benchmarks/mandato32/showcases/07_stormy_ocean_hero_rtx_1080p.png) |
| **8** | **Snowy Alpine Timber Village** | `boulder_01`, `dead_tree_trunk`, `Lantern_01` + 2K `snow_02`, `wood_planks` + warm emissive chalet window | [`08_alpine_village_hero_rtx_1080p.png`](benchmarks/mandato32/showcases/08_alpine_village_hero_rtx_1080p.png) |
| **9** | **Automotive Clear-Coat Showroom** | `ToyCar` (clearcoat metallic + chrome), `CesiumMilkTruck`, `WetFloorSign_01`, `Barrel_01` + 2K `marble_01`, `concrete_floor_02`, `metal_plate` (`115,470` tris) | [`09_automotive_showroom_hero_rtx_1080p.png`](benchmarks/mandato32/showcases/09_automotive_showroom_hero_rtx_1080p.png) |
| **10** | **Character Portrait & Calibration Studio** | Upright `CesiumMan`, `DamagedHelmet`, `AntiqueCamera`, `AnisotropyBarnLamp`, `Fox` + 18% Gray & Mirror Chrome calibration spheres + 2K `cobblestone_floor_05`, `marble_01`, `plastered_wall` | [`10_character_portrait_hero_rtx_1080p.png`](benchmarks/mandato32/showcases/10_character_portrait_hero_rtx_1080p.png) |
| **11** | **Stylized Anime Temple Courtyard** | Vermilion Torii + cel-shaded `CesiumMan` & `Fox`, `antique_katana_01`, `Lantern_01`, `boulder_01` + 2K `medieval_blocks_05` | [`11_anime_temple_hero_rtx_1080p.png`](benchmarks/mandato32/showcases/11_anime_temple_hero_rtx_1080p.png) |
| **12** | **Stylized Anime VFX & Refraction Arena** | Snell-refracted `DragonAttenuation`, `MosquitoInAmber`, `IridescenceLamp`, `WaterBottle`, glowing energy core + 2K `marble_01` | [`12_anime_vfx_arena_hero_rtx_1080p.png`](benchmarks/mandato32/showcases/12_anime_vfx_arena_hero_rtx_1080p.png) |
