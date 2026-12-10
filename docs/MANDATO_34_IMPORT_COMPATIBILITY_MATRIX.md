# MANDATO 34 — Import Compatibility Matrix & Pipeline Report (WS22 / WS23)

**Status**: glTF 2.0 / GLB: **`PRODUCTION_VERIFIED`** (within documented extension scope) · OBJ/STL: **`IMPLEMENTED`** · FBX: **`PARTIAL`** (Blender bridge required for binary FBX) · USD: **`NOT_IMPLEMENTED`** · Import Manager DDC cooking: **`PARTIAL`**.

## 1. Format & feature matrix

| Format | Importer | Real asset tested in M34 | Supported features | Not supported / limits |
| :--- | :--- | :--- | :--- | :--- |
| **GLB / glTF 2.0** | `engine_assets::import_gltf_with_options` | All 5 user GLBs (`modernlivingroom`, `Cozy Stone Village House`, `fsb_operator`, `base_mesh`, `sword_08`) + 91 CC0 pack | Scene hierarchy, negative-scale winding flip, MikkTSpace tangents, `TEXCOORD_0`/`1`, morph target deltas, skins/joints/animations, `KHR_materials_clearcoat`, `_transmission`, `_volume`, `_ior`, `_sheen`, `_iridescence`, `_anisotropy`, `_emissive_strength`, `_unlit`, `KHR_texture_transform`, **Mandato 34 `preserve_instancing`** & **`bake_skinned_rest_pose`** | `KHR_draco_mesh_compression`, `EXT_meshopt_compression`, `KHR_texture_basisu` (KTX2), `KHR_materials_specular`, `KHR_lights_punctual` (reported as warnings, not decoded) |
| **OpenEXR (`.exr`)** | `engine_render::hdri_studio` (`exr 1.74`) | All 6 user 4K EXRs (PIZ, ZIP) | Linear FP32/FP16 RGB/RGBA scanline, DDC cache, thumbnails, SH9 + GGX prefilter | Deep EXR, multi-part EXR |
| **Radiance (`.hdr`)** | `engine_render::hdri_studio` | 12 Poly Haven 2K `.hdr` | Linear FP32 RGBE, DDC cache, SH9 + GGX | — |
| **OBJ / MTL** | `engine_assets::obj_loader` (`tobj 4.0`) | Unit tests | Positions, normals, UVs, MTL materials | Nurbs/curves |
| **STL** | `engine_assets::fbx_stl_loader` | Unit tests | Binary & ASCII triangle soups | No UVs/materials |
| **FBX** | `engine_assets::fbx_stl_loader` + `fbx_binary_anim` | Not present in user dir | ASCII FBX + animation clips; binary FBX requires external Blender CLI bridge | No native full binary FBX mesh importer |
| **USD / USDZ / `.blend`** | — | Not present in user dir | Not implemented | Out of scope for M34; use glTF export |

## 2. Mandato 34 improvements verified by code & tests

1. **`GltfImportOptions::preserve_instancing`** ([`crates/engine_assets/src/lib.rs`](../crates/engine_assets/src/lib.rs)):
   - Emits each glTF mesh **once** in mesh space and records every rigid referencing node in `ImportedAssetBundle::node_instances` (mirrored/sheared nodes are still baked with flipped winding).
   - Impact on `Cozy Stone Village House.glb` (58 meshes, 503 nodes): GPU mesh memory dropped from **14.3M duplicated triangles (~700 MB)** to **405K unique triangles (46.9 MB)**!
2. **`GltfImportOptions::bake_skinned_rest_pose`** ([`crates/engine_assets/src/lib.rs`](../crates/engine_assets/src/lib.rs)):
   - Evaluates per-joint `JointWorld * InverseBind` LBS for static display, with a degenerate-rig guard (`max_ibm_t > 1.0 && max_joint_t < 1e-3`) for FBX→glTF conversions whose joint node TRS were stripped to identity (`base_mesh.glb`).
   - Result: both `fsb_operator.glb` (previously upside-down & tiny) and `base_mesh.glb` (degenerate joint nodes) render upright and intact in the same scene!
3. **Automated tests**: [`crates/engine_assets/tests/m34_gltf_import_options.rs`](../crates/engine_assets/tests/m34_gltf_import_options.rs) — 2/2 PASS.

## 3. Import Manager (`WS23`) honest status

`engine_assets::import_manager::AssetImportManager` performs parallel BLAKE3 content hashing, glTF extension auditing, and incremental index tracking (`Saved/DDC/mandato33_import_index.json`), while `engine-cli cook` performs standalone `.emesh` (`meshopt`) and `.etex` (BC1/BC4/BC5) cooking. Unified end-to-end async cooking + 9-stage telemetry inside `AssetImportManager::execute_incremental_batch` remains **`PARTIAL`**.
