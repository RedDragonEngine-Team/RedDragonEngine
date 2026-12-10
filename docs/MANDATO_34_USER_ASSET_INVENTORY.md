# MANDATO 34 — User Asset Inventory (WS22 / WS23 / §1.2)

Source: `D:\materiale-per-engine` — opened **strictly read-only** (binary read handles only; no file was modified,
renamed, moved or copied into git). Scan tool: [`tools/mandato34/glb_inventory.py`](../tools/mandato34/glb_inventory.py)
(pure-Python GLB JSON-chunk + EXR header parser). Raw output with per-file hashes:
[`benchmarks/mandato34/user_asset_inventory.json`](benchmarks/mandato34/user_asset_inventory.json).

All entries are classified **`USER_LOCAL / LICENSE_UNKNOWN`**: none is redistributed, committed, or published.
Derived data (decoded textures, HDRI DDC, thumbnails) lives only in git-ignored `Saved/DDC/`.

## 1. Totals

| Metric | Value |
| :--- | :--- |
| Files | **11** (1.28 GB) |
| Directories | `3d/Modelli 3d/` (+ `Cozy Stone Village House GLB/`), `HDRIs/{Abandoned & Ruins, Coast & Water, Desert & Arid}` |
| Formats present | **GLB ×5**, **OpenEXR ×6** |
| Formats searched but **absent** | glTF (text), FBX, OBJ, USD/USDZ/USDA/USDC, `.blend`, `.hdr`, PNG/JPEG/TIFF/TGA loose textures, DDS, KTX/KTX2, archives (zip/7z/rar) |

## 2. 3D models (GLB)

| File | Size | Generator | Nodes | Meshes / prims | Unique tris (glTF accessors) | Tris after node instancing* | Materials | Textures (embedded) | Skins / joints | Anim | glTF extensions |
| :--- | ---: | :--- | ---: | ---: | ---: | ---: | ---: | :--- | :--- | :--- | :--- |
| `modernlivingroom.glb` | 241 MB | Unreal Engine 5.8.2 | 1684 | 1540 / 1566 | 2,051,890 | 2,439,918 | 156 | 106 PNG (2²…4096²) | — | — | `KHR_materials_specular`, `_unlit`, `_ior`, `_clearcoat`, `KHR_texture_transform`, `KHR_lights_punctual` (1 light) |
| `Cozy Stone Village House.glb` | 387 MB | Unreal Engine 5.2.1 | 503 | 58 / 59 | 405,599 | **14,270,408** | 54 | 161 PNG (1K–4K) | — | — | `KHR_lights_punctual` (14 lights) |
| `fsb_operator.glb` | 83 MB | fab-model-conversion | 151 | 41 / 41 | 114,266 | 114,266 | 13 | 34 JPEG/PNG (1K–4K) | 27 skins / 165 joint refs | 1 (`Animation`) | `KHR_materials_transmission`, `_specular`; 2 UV sets |
| `base_mesh.glb` | 101 MB | fab-model-conversion | 216 | 27 / 27 | 79,060 | 79,060 | 4 | 12 JPEG/PNG (2K–4K) | 27 skins / 465 joint refs | — | — |
| `sword_08.glb` | 4.5 MB | fab-model-conversion | 5 | 1 / 1 | 3,044 | 3,044 | 1 | 3 (4K) | — | — | — (normal + occlusion maps) |

\* "Tris after node instancing" = triangles the Mandato 33 importer actually produced, because it baked **one full vertex copy per
referencing glTF node**. The village house references its 58 meshes from 503 nodes (stones/tiles reused ≈35×), which inflated it
from 405K unique to 14.3M stored/rendered triangles. Mandato 34 adds `GltfImportOptions::preserve_instancing` (see Import report).

Content categories actually available: **architectural interior** (living room), **building exterior** (stone house), **2 rigged
characters** (realistic female pirate "base_mesh", military operator), **1 prop** (sword). **Not available** in the user folder:
vehicles, vegetation/trees, water, anime/stylized characters, terrain. For those categories the authorised, licence-verified
CC0 pack below is used and labelled as such.

Asset authoring observations (not engine bugs, documented):
- `modernlivingroom.glb` ships UE's **HDRI backdrop** (`HDRI_Sky_Geometry`, a 2 km sphere, and `HDRI_Floor_Geometry`) and 9 materials
  exported as **magenta fallback** (`baseColor = emissive = [1,0,1]`, e.g. `M_Kitchen_Surface_86…`, `M_Partition_Surface_07…`) — the
  UE exporter's marker for materials it could not bake. They render magenta in every renderer because that is the authored data.
- Both UE exports carry `KHR_lights_punctual` (1 and 14 lights); the importer does not yet instantiate glTF punctual lights.

## 3. HDRIs (OpenEXR)

| File | Size | Resolution | Channels | Compression | Tiled |
| :--- | ---: | :--- | :--- | :--- | :---: |
| `Abandoned & Ruins/bellapais_abbey_cloister_4k.exr` | 77.5 MB | 4096×2048 | B,G,R FLOAT | PIZ | no |
| `Abandoned & Ruins/bellapais_abbey_ruins_4k.exr` | 81.5 MB | 4096×2048 | A,B,G,R FLOAT | PIZ | no |
| `Coast & Water/docklands_02_4k.exr` | 79.8 MB | 4096×2048 | A,B,G,R FLOAT | PIZ | no |
| `Coast & Water/sundowner_overlook_4k.exr` | 83.1 MB | 4096×2048 | A,B,G,R FLOAT | PIZ | no |
| `Desert & Arid/aarfontein_dawn_4k.exr` | 92.1 MB | 4096×2048 | A,B,G,R FLOAT | ZIP | no |
| `Desert & Arid/valley_of_desolation_4k.exr` | 78.8 MB | 4096×2048 | A,B,G,R FLOAT | PIZ | no |

Before Mandato 34 the engine could **not** read any of these (only Radiance `.hdr` was supported). Luminance statistics, sun
extraction and timings per HDRI are in the HDRI report.

## 4. Authorised, licence-verified supplementary pack (CC0 / Khronos)

The Mandato 32 manifest `assets/manifests/mandato32_production_assets.json` (tracked, SHA-256 per asset, public URLs) was re-fetched
with the existing `tools/fetch_mandato32_assets.ps1` into git-ignored `Saved/ContentPacks/mandato32_cc0/` (557 MB, 357 files):
**91/91 assets downloaded with byte-identical SHA-256** to the tracked manifest (Poly Haven CC0 ×75, Khronos glTF-Sample-Assets ×16;
`Buggy.glb` and `FlightHelmet.glb` GLB variants return HTTP 404 upstream exactly as recorded in Mandato 32). Categories: furniture 18,
PBR texture sets 22, HDRIs 12 (`.hdr` 2K), vegetation 9, rocks 8, industrial 6, transparency 3, BRDF diagnostics 3, vehicles 2,
rigged characters 4. Re-fetch manifest: [`benchmarks/mandato34/cc0_refetch_manifest.json`](benchmarks/mandato34/cc0_refetch_manifest.json).
