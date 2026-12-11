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
