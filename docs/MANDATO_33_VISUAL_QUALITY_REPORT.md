# MANDATO 33 — Visual Quality & Curated Vertical Slices Report (`WS16`, `WS17`, `WS18`, `WS21`)

**Slice Manifest**: [mandato33_vertical_slices.json](file:///d:/Storage/Project/Engine/docs/benchmarks/mandato33/mandato33_vertical_slices.json)  
**All PNGs**: Natively rendered by RedDragonEngine on `NVIDIA GeForce RTX 5060 Ti` (`docs/benchmarks/mandato33/slices/`, `hdri_lab/`, `rtx_opt/`, `shared_pathtracer/`). Zero external renders.

## 1. Five Curated Real-Asset Vertical Slices (`1920×1080` Raster + Hardware RTX)

| Slice | Real User + CC0 Assets Featured | Source Triangles | 1080p Raster (ms / FPS) | 1080p RTX (ms) | Visual Findings |
| :--- | :--- | ---: | ---: | ---: | :--- |
| **`01_urban_realistic`** | User `Hospital_Waiting_Bench.glb` (from `.zip`) + `CesiumMilkTruck` + `ToyCar` + `Lantern_01` + 2K wet asphalt/brick/cobble | `218,370` | `1.00 ms` (`1002.1 FPS`) | `21.34 ms` | Clean bench contact shadows, wet asphalt specular reflections |
| **`02_furnished_apartment`** | User `sm_custom_sneakers_lod0.glb` + Poly Haven `Sofa_01`, `ArmChair_01`, `CoffeeTable_01`, `ClassicConsole_01`, `anthurium_botany_01`, `Lantern_01` + refractive glass orb | `172,423` | `2.46 ms` (`406.0 FPS`) | `41.17 ms` | Rich wood/plaster/brick PBR + soft RT shadows + warm interior bounce |
| **`03_automotive_scifi_showroom`** | User `sci_fi_turret.glb` (130 meshes, 4K PBR) + User `ak47fbx.glb` (4K PBR) + `ToyCar` (clearcoat) + `DamagedHelmet` + Gray/Chrome spheres | `175,026` | `0.89 ms` (`1128.3 FPS`) | `21.62 ms` | Crisp metallic turret reflections on marble floor; verified with 5 real `.hdr` IBLs |
| **`04_forest_cottage_nature`** | User `realistic_wooden_cottage_garden_house_3d_model.glb` (392 meshes, 859K tris, 33×4K PBR) + User `Realistic Beech Tree 3D Vegetation.glb` (71K tris) + Poly Haven boulders + forest stream | **`1,676,278`** | `2.65 ms` (`377.9 FPS`) | `42.79–89.64 ms` | Crisp alpha-tested foliage shadows, water reflection of cottage & tree, misty `spruit_sunrise_2k.hdr` sky |
| **`05_character_hero_studio`** | User `realistic_man_base_mesh_rigged_and_ready_free.glb` (69K tris, 169 bones, 4K skin) + User `cyborg_with_thermal_katana.glb` (106K tris, 30 PBR maps, glowing katana) + `free_game_character_ancient.glb` | `227,615` | `0.88 ms` (`1130.1 FPS`) | `34.95 ms` | Crisp 4K skin detail + glowing red `KHR_materials_emissive_strength` thermal katana; Z-up rig normalization documented for `ancient_hero` |

## 2. Shared-Scene Path Tracer Ground-Truth Comparison (`WS16`)

- Exported `2,329` live triangle primitives + lights + camera + native `studio_small_09_2k.hdr` directly from `EngineContext::world` via `build_pt_scene_from_world`.
- Rendered `shared_scene_raster_512.png`, `shared_scene_rtx_512.png`, and `shared_scene_pathtracer_64spp_512.png` (`52.13 s` CPU 64 SPP).
- **Visual Alignment**: 1:1 studio softbox reflection on Chrome ball, matte diffuse response on 18% Gray ball, and Snell glass refraction on Glass ball.
- **Honest Metric Note**: Un-denoised 64-SPP Monte Carlo noise produces raw pixel `PSNR = 11.99 dB` / `SSIM = 0.138` against temporally denoised RTX; higher SPP (256–512) or OIDN/bilateral denoising is recommended for automated pixel-level regression gates.
