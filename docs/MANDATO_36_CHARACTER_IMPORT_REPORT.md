# Mandato 36 — Character and Animation Import Report (Initial)

## Inventory signal

The refreshed asset scan found 5,468 FBX files (10.63 GiB): 5,453 in `Animazioni fab` and 15 in `3d`. The filenames include standalone animation collections and character/model assets. The inventory scanner hashes and classifies filenames but does not parse FBX skeletons or clips, so these counts are format counts rather than successful-import counts.

## Changes

- Binary FBX continues to use the Blender adapter first when it can convert full model content.
- When that conversion fails, `engine_assets::fbx_stl_loader::import_fbx` now tries the existing native Binary FBX skeleton/animation parser. It returns an animation-only bundle only when there are actual animation tracks. The bundle warning explicitly says geometry and materials were not imported.
- The higher-level importer accepts animation-only bundles and does not immediately retry an external conversion just because the bundle has no meshes.
- Blender conversion output is written below the system temporary directory, never beside the original asset. Importer-owned output is removed after parsing, on conversion failure, and after the higher-level import path consumes it.
- Skeleton diagnostics now report duplicate names (case-insensitive), cyclic ancestry, non-finite local/root transforms and inverse-bind matrices, singular inverse-bind matrices, and non-normalized bind rotations, in addition to the prior root/parent checks. These remain diagnostics; no source rig is automatically changed.
- Bundle validation checks active mesh joint indices through explicit mesh-to-skeleton bindings and checks clip track indices against explicit clip-to-skeleton bindings. It also checks finite/in-range strictly increasing key times, finite translations/scales, normalized quaternions, and notify times. These checks are appended to importer warnings/errors; unbound multi-skeleton bundles remain explicitly ambiguous.

## Real asset verification

- Fixture: user-owned `Animazioni fab/Animations/bow_greeting.fbx`; SHA-256 is available in the full M36 asset manifest.
- Native animation parser test: `selected_binary_fbx_animation_imports_a_real_clip_when_configured`, using `RED_DRAGON_M36_FBX_FIXTURE`. It calls the native animation-only path directly and requires a non-empty skeleton and clip.
- Observed fixture output: 78 bones, 77 animation tracks, 4.967 seconds.
- Blender adapter test: `selected_binary_fbx_conversion_uses_temp_storage_when_configured`, using `RED_DRAGON_M36_FBX_CONVERSION_FIXTURE`. It verifies output under the system temp directory, confirms no sibling `.converted.glb` is created next to the source, then removes the generated temporary file.
- Skeleton diagnostics regression test: `skeleton_validation_reports_cycles_duplicate_names_and_non_finite_bind_data`.

The native fallback intentionally does not import FBX mesh geometry, materials, morphs, or cloth. Full FBX geometry import remains adapter-based and is not described as native. A complete audit of the thousands of FBX files and retargeting validation across their skeleton families remains outstanding.

## Skin-to-skeleton binding verification (2026-12-11)

- `ImportedAssetBundle::mesh_skeleton_bindings` now records the glTF skin index for each retained skinned mesh; non-skinned imports initialize the map empty. The field is serde-defaulted for older serialized bundles.
- `ImportedAssetBundle::animation_skeleton_bindings` now aligns with `animations`. The glTF importer maps every animation channel independently against every skin's joint-node map and emits only non-empty clip/skeleton pairs. Older bundles deserialize with an empty map.
- The Remy importer regression verifies every retained weighted mesh resolves to a valid skeleton and that active joint indices fit that skeleton's palette.
- The importer measures bind-pose displacement with runtime CPU LBS. If a skin moves more than `max(5 mm, 1% of mesh AABB diagonal)` at rest, it rebuilds that skin palette's inverse-bind matrices from the imported joint hierarchy, in memory only, and accepts the repair only if all bound meshes then pass the same tolerance. It records the repair count and a bundle warning. `interchange::validate_imported_bundle` independently checks the imported result and reports any remaining displacement; it does not mutate the bundle or source.
- Real fixture: read-only `D:\materiale-per-engine\3d\Modelli 3d\fsb_operator.glb`. The opt-in `selected_real_gltf_skin_binding_and_animation_are_consistent` test imported 41 meshes and 27 skins, bound all 27 skinned meshes, rebuilt all 27 inverse-bind palettes, verified source-position preservation below 0.0001 m on each part, produced 27 explicitly bound animation clips, and validated every clip's track indices. The tested pair was `Skeleton_25` (28 bones, 23 tracks), with 0.2283 m maximum sampled CPU-skinned displacement over 13 samples.
- Cross-asset bind-pose regression: `selected_real_gltf_bind_pose_repair_fixture_set_preserves_source` passed on read-only `mac10.glb` (5 weighted meshes; 5 palettes rebuilt) and `base_mesh.glb` (27 weighted meshes; 27 palettes rebuilt). Every weighted mesh passed the runtime CPU-LBS bind-pose tolerance, bundle validation reported no remaining bind-pose warnings, and each file's BLAKE3 hash was identical before and after import.
- The fixture test used the test executable with its working directory on `E:` because the project's default `Saved/DDC` cache resides on `C:` and that volume had no free space. The source GLB was not modified.
- Verification: the Remy and real GLB fixture tests pass. The latest full `engine_assets` run had 53 passing and the same three DragonVault environment/data failures: standalone `content/official` folder missing, local curated asset count 1,278 vs. expected 1,500, and an O(1) lookup assertion.

This verifies the imported glTF animation channels against all 27 skeleton palettes on a real asset. It does not validate all possible assets or implement GPU skinning.

## Live Vulkan skinned TAA capture (2026-12-11)

- The first live capture exposed a detached `Object_15_p0`. Its skin palette contained `Spine` and `LeftShoulder` but omitted the animated `Spine2` ancestor. The glTF importer now preserves the original palette joints at their original indices and appends missing ancestors as helper bones, with their local transforms and animation channels. The fixture regression confirms `LeftShoulder` is parented to `Spine2` and its bind-pose offset is below 0.05 m (measured 0.0263 m; the prior offset was 1.157 m).
- Added `--mandato36-skin-aa --asset <path> [--tag <tag>]` to render imported skinned meshes with each part's matching sampled clip through the live Vulkan TAA path. The probe preserves imported materials and textures, uploads CPU-skinned vertices for every mapped part each frame, and requires measurable deformation plus temporal draw activity.
- Real fixture: `fsb_operator.glb`; all 27 weighted mesh parts, 31,593 vertices total, 27 skeleton-specific clips and 27 animated skeletons were uploaded. The importer rebuilt 27 inverse-bind palettes after the rest-pose check. Across 24 captures, maximum vertex displacement was 0.2734 m (previous capture: 0.4727 m). With original materials, each capture reported 26 opaque skinned draws, one translucent item, and one reactive draw. The `eyes` material is translucent and participates in the TAA reactive path.
- Repro command: `cargo run --offline -p dragon_graphics_ultimate -- --mandato36-skin-aa --asset "D:\\materiale-per-engine\\3d\\Modelli 3d\\fsb_operator.glb" --tag <unique-tag>`; optional `RED_DRAGON_M36_TEXTURE_CACHE` and `RED_DRAGON_M36_OUTPUT_ROOT` redirect generated files when needed.
- Evidence: `benchmarks/mandato36/Character/real-skinned-taa-20261211/skin_aa_report.json` and representative `taa_skin_motion_08.png`, refreshed from the repaired live capture. The full 24-frame sequence and extracted texture cache remain on the configured `E:` evidence/cache directories. The detached part is no longer visible. The prior bind-pose diagnostic measured p95 displacements from 0.0254 m to 0.4353 m (maximum 0.4574 m); the in-memory palette repair reduces all 27 rest-pose offsets below 0.0001 m. Material/deformation quality and production sign-off remain open.

This is a live CPU-skinning upload and raster velocity-path integration check for all retained weighted parts in this fixture. It does not benchmark GPU skinning or certify deformation quality, temporal image quality, or production-ready character presentation.

## Live FBX retargeted Remy capture (2026-12-11)

- Fixture: repository character `assets/characters/remy/Remy.glb` plus read-only user animation `D:\materiale-per-engine\Animazioni fab\Animations\bow_greeting.fbx`.
- Command: `cargo run --offline -p dragon_graphics_ultimate -- --mandato36-skin-aa --asset assets/characters/remy/Remy.glb --animation "D:\materiale-per-engine\Animazioni fab\Animations\bow_greeting.fbx" --tag <unique-tag>`.
- The 24-frame live Vulkan TAA sequence rendered five skinned draws per frame. At the bow peak (1.242 s), both feet remain within 3.7 cm of the retargeted source contact target; the shoes visibly contact the floor in the capture. The actor root remains unshifted.
- The Remy body mesh reached 1.6467 m maximum sampled CPU-skinned vertex displacement; across all live skinned parts, the capture report records 1.7443 m maximum displacement. The bow pose deforms the torso substantially, so this is not a quality sign-off.
- Capture report and PNGs are on the evidence volume at `E:\RedDragonEngine-M36-evidence\remy-bow-ik-20261211a`; they are not checked into the repository. The FBX remains unchanged.

This verifies the external animation path through real import, hierarchy-aware retargeting, baked leg IK, CPU skin upload, and live TAA rasterization for one character and one clip. It does not establish support across other naming conventions or certify production character quality.

## Cross-rig FBX retarget sample (2026-12-11)

- The opt-in `selected_real_fbx_clip_retargets_to_zombie_rig` test applies the same read-only `bow_greeting.fbx` animation to the repository Zombie GLB's `Armature` (66 bones), then CPU-skins the largest weighted mesh over all 150 samples at 30 Hz.
- It resolves 61 animation tracks, keeps all mesh vertices finite, measures maximum displacement of 0.7358 m, and records 0.01894 m maximum planted-foot error. This verifies a second target rig; it does not prove broad retarget compatibility.
- The user asset `fsb_operator.glb` imports as 27 skeletons distributed across its modular mesh parts. No individual imported skeleton exposed unique complete left and right thigh/shin/foot chains for the whole-body contact regression, so it remains useful for modular skinning validation but not for this cross-rig IK sample.
