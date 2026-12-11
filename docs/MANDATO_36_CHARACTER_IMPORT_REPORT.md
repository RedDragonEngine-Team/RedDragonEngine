# Mandato 36 — Character and Animation Import Report (Initial)

## Inventory signal

The refreshed asset scan found 5,468 FBX files (10.63 GiB): 5,453 in `Animazioni fab` and 15 in `3d`. The filenames include standalone animation collections and character/model assets. The inventory scanner hashes and classifies filenames but does not parse FBX skeletons or clips, so these counts are format counts rather than successful-import counts.

## Changes

- Binary FBX continues to use the Blender adapter first when it can convert full model content.
- When that conversion fails, `engine_assets::fbx_stl_loader::import_fbx` now tries the existing native Binary FBX skeleton/animation parser. It returns an animation-only bundle only when there are actual animation tracks. The bundle warning explicitly says geometry and materials were not imported.
- The higher-level importer accepts animation-only bundles and does not immediately retry an external conversion just because the bundle has no meshes.
- Blender conversion output is written below the system temporary directory, never beside the original asset. Importer-owned output is removed after parsing, on conversion failure, and after the higher-level import path consumes it.
- Skeleton diagnostics now report duplicate names (case-insensitive), cyclic ancestry, non-finite local/root transforms and inverse-bind matrices, singular inverse-bind matrices, and non-normalized bind rotations, in addition to the prior root/parent checks. These remain diagnostics; no source rig is automatically changed.
- Bundle validation now checks active mesh joint indices against the only skeleton when the bundle has exactly one; it validates clip track indices, finite/in-range strictly increasing key times, finite translations/scales, normalized quaternions, and notify times. These checks are also appended to importer warnings/errors. With zero or multiple skeletons, the report explicitly says joint-to-skeleton association cannot be verified without a binding map.

## Real asset verification

- Fixture: user-owned `Animazioni fab/Animations/bow_greeting.fbx`; SHA-256 is available in the full M36 asset manifest.
- Native animation parser test: `selected_binary_fbx_animation_imports_a_real_clip_when_configured`, using `RED_DRAGON_M36_FBX_FIXTURE`. It calls the native animation-only path directly and requires a non-empty skeleton and clip.
- Observed fixture output: 78 bones, 77 animation tracks, 4.967 seconds.
- Blender adapter test: `selected_binary_fbx_conversion_uses_temp_storage_when_configured`, using `RED_DRAGON_M36_FBX_CONVERSION_FIXTURE`. It verifies output under the system temp directory, confirms no sibling `.converted.glb` is created next to the source, then removes the generated temporary file.
- Skeleton diagnostics regression test: `skeleton_validation_reports_cycles_duplicate_names_and_non_finite_bind_data`.

The native fallback intentionally does not import FBX mesh geometry, materials, morphs, or cloth. Full FBX geometry import remains adapter-based and is not described as native. A complete audit of the thousands of FBX files and retargeting validation across their skeleton families remains outstanding.

## Skin-to-skeleton binding verification (2026-12-11)

- `ImportedAssetBundle::mesh_skeleton_bindings` now records the glTF skin index for each retained skinned mesh; non-skinned imports initialize the map empty. The field is serde-defaulted for older serialized bundles.
- The Remy importer regression verifies every retained weighted mesh resolves to a valid skeleton and that active joint indices fit that skeleton's palette.
- Real fixture: read-only `D:\materiale-per-engine\3d\Modelli 3d\fsb_operator.glb`. The opt-in `selected_real_gltf_skin_binding_and_animation_are_consistent` test imported 41 meshes and 27 skins, bound all 27 skinned meshes, and sampled the first supported animation over 13 times. Maximum CPU-skinned vertex displacement was 0.2045 m.
- The fixture test used the test executable with its working directory on `E:` because the project's default `Saved/DDC` cache resides on `C:` and that volume had no free space. The source GLB was not modified.
- Verification: the Remy test passed; all 55 `engine_assets` tests were also run from the `E:` working directory, with 52 passing and three existing DragonVault tests failing due to environment/data expectations (standalone `content/official` folder missing, local curated asset count 1,278 vs. expected 1,500, and an O(1) lookup assertion). The real GLB fixture test passed in that same run.

This verifies the first glTF skin binding path and one animated skeleton on a real asset. It does not yet verify all animation channels against all 27 skeletons, runtime GPU skinning, or visible character quality.

## Live Vulkan skinned TAA capture (2026-12-11)

- Added `--mandato36-skin-aa --asset <path> [--tag <tag>]` to render a real imported, retained skinned mesh with a sampled clip through the live Vulkan TAA path. The probe selects the largest mesh bound to the first animation skeleton, uploads CPU-skinned vertices each frame, and requires nonzero measured deformation plus raster `skinned_draws`.
- Real fixture: `fsb_operator.glb`; mesh `Object_0_p0` (2,685 vertices), skeleton `Skeleton_0` (3 bones), clip `Animation` (7.733 s). Across 24 samples, maximum vertex displacement was 0.2084 m. Each of the 24 live captures observed one skinned raster draw.
- Repro command: `cargo run --offline -p dragon_graphics_ultimate -- --mandato36-skin-aa --asset "D:\\materiale-per-engine\\3d\\Modelli 3d\\fsb_operator.glb" --tag <unique-tag>`; optional `RED_DRAGON_M36_TEXTURE_CACHE` and `RED_DRAGON_M36_OUTPUT_ROOT` redirect generated files when needed.
- Committed evidence: `benchmarks/mandato36/Character/real-skinned-taa-20261211/skin_aa_report.json` and a representative `taa_skin_motion_08.png`. The full 24-frame sequence and extracted texture cache remain on the configured `E:` evidence/cache directories.

This is a live CPU-skinning upload and raster velocity-path integration check for one mesh. It does not assemble the complete character, prove quality across the asset's other 26 skeletons, benchmark GPU skinning, or certify temporal image quality.
