# MANDATO 33 — User 3D Asset Inventory (`WS02`)

**Source Directory (Strictly Read-Only)**: `C:\Users\Michele\Desktop\Asset 3D`  
**Machine-Readable JSON**: [user_asset_inventory.json](file:///d:/Storage/Project/Engine/docs/benchmarks/mandato33/user_asset_inventory.json)  
**Reproducible Command**:
```powershell
target\release\engine-cli.exe scan-assets --dir "C:\Users\Michele\Desktop\Asset 3D" --out docs/benchmarks/mandato33/user_asset_inventory.json
```

## 1. Executive Summary

- **Total Files Discovered**: `11` (`10` `.glb` + `1` `.zip` containing `.glb`, auto-extracted read-only into `Saved/DDC/user_zip_extract/`)
- **Total Size on Disk**: `1,003,532,539 bytes` (`957.04 MiB`)
- **Total Geometry**: `1,306,702` triangles · `936,114` vertices
- **Compatibility Status**: `8 Valid`, `3 ValidWithWarnings` (`KHR_materials_specular` deserialized-only warning), `0 Incomplete`, `0 Incompatible`, `0 Damaged`
- **Exact Duplicates (BLAKE3)**: `0`
- **License Governance**: All `11` assets lack verifiable redistribution provenance and are tagged **`USER_LOCAL / LICENSE_UNKNOWN`** (`distributable_in_public_packs: false`), strictly excluded from Git and public content packs.
- **Read-Only Integrity**: Zero files in `C:\Users\Michele\Desktop\Asset 3D` were modified, moved, renamed, or deleted.

## 2. Complete Per-Asset Inventory

| File Name | Format | Size (MiB) | BLAKE3 (12) | Meshes | Vertices | Triangles | Mats | Textures (Max Res) | Skel / Bones | Anims | Physical Size (m) | Extensions | Status |
| :--- | :--- | ---: | :--- | ---: | ---: | ---: | ---: | :--- | :--- | ---: | :--- | :--- | :--- |
| `Realistic Beech Tree 3D Vegetation.glb` | GLB | 17.51 | `71087b6aec7f` | 2 | 92,381 | 70,868 | 2 | 4 (`2048x2048`) | 0 / 0 | 0 | 9.32 × 9.00 × 11.44 | `KHR_materials_specular` | `ValidWithWarnings` |
| `ak47fbx.glb` | GLB | 22.27 | `37b23afaa43d` | 1 | 21,440 | 31,020 | 1 | 3 (`4096x4096`) | 0 / 0 | 0 | 0.07 × 0.89 × 0.26 | — | `Valid` |
| `cyborg_with_thermal_katana.glb` | GLB | 260.55 | `f25e2ee92b36` | 12 | 80,629 | 106,059 | 9 | 30 (`4096x4096`) | 7 / 102 | 0 | 2.01 × 12.41 × 7.20 | `KHR_materials_emissive_strength` | `Valid` |
| `free_game_character_ancient.glb` | GLB | 265.16 | `9927ed49869b` | 5 | 30,136 | 52,076 | 5 | 15 (`4096x4096`) | 5 / 63 | 1 | 2.19 × 0.59 × 2.95 | — | `Valid` |
| `free_male_body_low_poly_fre.glb` | GLB | 45.03 | `b3e56e0d7766` | 7 | 32,068 | 49,437 | 3 | 6 (`4096x4096`) | 7 / 181 | 1 | 69.03 × 188.98 × 36.58 (cm) | `KHR_materials_specular` | `ValidWithWarnings` |
| `hospital_waiting_bench_glb.zip` | ZIP(GLB) | 16.56 | `778fc769e76e` | 1 | 3,081 | 4,756 | 1 | 3 (`2048x2048`) | 0 / 0 | 0 | 0.99 × 2.27 × 0.60 | — | `Valid` |
| `realistic_man_base_mesh_rigged_and_ready_free.glb` | GLB | 46.88 | `bb7d7ace2c75` | 7 | 57,101 | 69,480 | 1 | 4 (`4096x4096`) | 7 / 169 | 1 | 67.42 × 183.53 × 34.76 (cm) | `KHR_materials_specular` | `ValidWithWarnings` |
| `realistic_wooden_cottage_garden_house_3d_model.glb` | GLB | 245.07 | `de8a7bd4d9bf` | 392 | 555,205 | 859,352 | 12 | 33 (`4096x4096`) | 0 / 0 | 0 | 1722.9 × 637.8 × 1367.4 (cm) | — | `Valid` |
| `sci_fi_turret.glb` | GLB | 36.29 | `1291d0fbc135` | 130 | 24,487 | 19,618 | 1 | 4 (`4096x4096`) | 0 / 0 | 0 | 232.5 × 203.1 × 156.3 (cm) | — | `Valid` |
| `sm_custom_sneakers_lod0.glb` | GLB | 1.70 | `715477a3ea9c` | 1 | 39,336 | 43,672 | 1 | 0 | 0 / 0 | 0 | 0.42 × 0.26 × 0.13 | — | `Valid` |
| `source.glb` | GLB | 0.01 | `24835a65475b` | 1 | 250 | 364 | 1 | 0 | 0 / 0 | 0 | 2.00 × 2.00 × 5.43 | — | `Valid` |

## 3. Scale & Authoring Findings Uncovered by Real Assets

1. **Centimeter-Authored Exports**: `realistic_wooden_cottage_garden_house_3d_model.glb`, `sci_fi_turret.glb`, `realistic_man_base_mesh_rigged_and_ready_free.glb`, and `free_male_body_low_poly_fre.glb` were authored in centimeters (100× meter scale). Ground-contact normalization (`target_height_m`) in `spawn_real_gltf_asset` automatically normalizes them cleanly to physical meters.
2. **Z-Up Blender Rig Exports**: `free_game_character_ancient.glb` (`2.19 × 0.59 × 2.95`) was authored Z-up without a node-level Y-up root transform.
3. **4K Texture Density**: `realistic_wooden_cottage_garden_house_3d_model.glb` (33 × 4K maps) and `cyborg_with_thermal_katana.glb` (30 × 2K/4K maps) stress-tested BC7 compression, mipmap generation, and deferred GPU texture retirement (`clear_managed_textures`).
