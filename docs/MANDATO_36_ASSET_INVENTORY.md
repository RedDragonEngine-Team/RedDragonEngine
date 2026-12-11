# Mandato 36 — Refreshed User Asset Inventory

## Scan method and comparison

- Source: `D:\\materiale-per-engine`; scanned recursively in read-only mode by `tools/mandato35/asset_inventory_m35.py`.
- Full per-file SHA-256 manifest: [`user_asset_inventory_m36.json`](benchmarks/mandato36/Assets/user_asset_inventory_m36.json).
- 5,924 files, 19,318,074,201 bytes (17.991 GiB).
- M35 comparison: 280/280 old paths remain with identical SHA-256; 5,644 new files; 0 missing and 0 modified files.
- New files account for 12,992,751,443 bytes (about 12.10 GiB).
- No source assets were copied into the repository.

## Format counts

| Format | Files | Notes |
|---|---:|---|
| `.fbx` | 5,468 | 10.63 GiB; 5,453 under `Animazioni fab`, 15 under `3d` |
| `.glb` / `.gltf` | 19 / 1 | Existing models plus new Fab content; detailed GLB structure is in the manifest |
| `.blend` | 26 | Blender project/source files; not counted as imported |
| `.usdc` | 19 | USD binary companions; not counted as natively imported |
| `.mtlx` / `.tres` | 19 / 19 | MaterialX and Godot resource companions |
| `.exr` | 30 | Includes existing HDRI and PBR data |
| `.png`, `.tga`, `.jpg`, `.jpeg` | 93, 11, 207, 1 | Textures and image assets |
| `.zip` | 5 | Archives were listed and hashed; not extracted |
| Other (`.ma`, `.bin`, `.pdf`, `.unitypackage`, `.txt`) | 5 | Not imported or executed |

## Character and animation evidence

- The scanner structurally identifies 3 rigged GLB assets. It does not parse FBX, Blender or USD skeleton structures, so no complete count of rigged FBX characters or embedded animation clips is claimed.
- The asset tree contains animation families including Fab `Animations`, Fight Mocap Animation Data, and Paragon animation sets; filename classification is not proof that every FBX contains a valid clip.
- The native Binary FBX animation reader was exercised against the real `bow_greeting.fbx` fixture. It produced a skeleton and animation clip through the new animation-only import path.
- The fixture test is opt-in via `RED_DRAGON_M36_FBX_FIXTURE`, so no user asset path is embedded in the repository test.
- `.blend`, `.usdc`, `.ma`, archives and `.unitypackage` support remains unverified or unsupported in this milestone.

## Import status

- glTF/GLB: existing native importer; prior M35 tests and reports cover existing models.
- Binary FBX model with Blender available: existing Blender-to-GLB adapter remains available; conversion output is temporary and cleaned after import.
- Binary FBX animation-only fallback: newly integrated native parser; reports animation tracks and explicitly states that geometry/materials were not imported.
- Binary FBX geometry/material native support: not claimed. If Blender conversion fails and the file is not supported as animation-only, import returns a diagnostic warning.
- Other formats: see importer and adapter distinctions above; no blanket native-support claim.
