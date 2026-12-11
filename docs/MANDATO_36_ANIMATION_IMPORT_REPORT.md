# Mandato 36 — FBX animation import report

Status: `IMPLEMENTED_AND_TESTED` for the native Binary FBX animation-only reader and the structural inventory described here. This does not claim complete FBX model, skin, or material import.

## Inventory run

- Source: `D:\\materiale-per-engine`, opened read-only.
- Evidence: [`fbx_animation_inventory_m36.json`](benchmarks/mandato36/Assets/fbx_animation_inventory_m36.json).
- Scanner: `cargo run --offline -p engine_assets --bin fbx_animation_inventory -- "D:\\materiale-per-engine" "docs\\benchmarks\\mandato36\\Assets\\fbx_animation_inventory_m36.json"`.
- The run completed over 5,468 FBX files. It read each file through the native Binary FBX animation parser; it did not alter, convert, or copy source assets.
- Header versions: FBX 7200: 1; 7300: 5,386; 7400: 43; 7500: 1; 7700: 35.

## Structural results

| Classification | Files | Meaning |
|---|---:|---|
| `animation_clip_parsed` | 4,364 | Has transform tracks, at least one multi-sample track, measurable transform change, and source time span greater than 1 ms |
| `pose_or_static_curves` | 1,096 | Has keyed curves, but does not pass all temporal-motion criteria; includes single-sample poses and static curves |
| `skeleton_without_animation` | 6 | Transform hierarchy but no keyed curves |
| `not_binary_fbx` | 2 | ASCII or unknown FBX representation; this binary-only scanner did not parse these |

The clips classified as moving contain 697,734 transform tracks and 54,050,297 keyframes in aggregate. Their mean source span is 2.477 seconds. These aggregate counts describe parser output, not unique animation takes or quality-validated motion. A file may contain a single FBX animation stack, and the scanner does not yet enumerate multiple stacks as separate clips.

Across all files, the parser reported model types including 869,220 `LimbNode` occurrences, 321 `Mesh`, 1,715 `Null`, 5,563 `Root`, plus smaller `Line`, `NurbsCurve`, and `NurbsSurface` totals. These are counts of FBX model nodes per file, not unique rigs or characters. 868,542 limb nodes have keyed tracks; static keyed poses are included in that keyed-node count.

## Classification and validation

The earlier broad rule “one or more tracks means animation” incorrectly classified rigged poses as clips. For example, `boy1.fbx` contains 119 tracks with one key per track and no temporal movement; it is now classified as `pose_or_static_curves`. A clip requires all of: tracks, multi-sample tracks, measurable transform change between samples, and source span above 0.001 seconds. This is a conservative structural heuristic; it does not validate semantic correctness, looping, root motion quality, coordinate conventions, or whether the motion is useful.

The parser report now retains FBX model subtype counts, keyed subtype counts, multi-sample and moving-track counts, unclamped source duration, and per-node Euler rotation-order counts. Autodesk's FBX order values 0–5 are converted using their declared intrinsic sequence; `SphericXYZ`/unknown values use an explicit XYZ fallback and are counted in `unsupported_rotation_order_nodes`. Tests cover the six axis compositions, transform-change thresholds, static sample rejection, model-type/count reconciliation on an opt-in real fixture, and static-pose-vs-clip classification. `cargo test --offline -p engine_assets --lib --bin fbx_animation_inventory` passed: 52 library tests and 1 scanner test, with no failures. The opt-in fixture is selected with `RED_DRAGON_M36_FBX_FIXTURE`; the test skips fixture-specific checks when unset.

The refreshed full-library inventory counts 877,181 transform nodes: order 0 (XYZ) 876,931; order 1 (XZY) 24; order 4 (ZXY) 75; order 5 (ZYX) 151; unsupported orders 0. Orders 1, 4 and 5 occur in the same static FBX hierarchy (`3d/Modelli 3d fab/fbx file/fbx file.fbx`), which has no animation tracks. The unit test covers their axis compositions and the parser was exercised on the real hierarchy containing all three orders; dynamic motion on non-default orders has not been demonstrated by the current asset set.

Representative real-file checks also parsed a Paragon v7300 animation (161 transform nodes/tracks, 1.0 s), `bow_greeting.fbx` v7400 (78 transform nodes, 77 tracks, 4.967 s), `boy1.fbx` v7200 (118 limbs plus one mesh; static one-sample pose), and `RM_Roll_back.fbx` v7700 (91 tracks, 1.167 s). The last three were rechecked with rotation-order diagnostics; all their nodes declare order 0. These prove reader operation on examples, not correctness for every downstream runtime use.

Runtime sampling follow-up: the opt-in `selected_binary_fbx_clip_samples_through_runtime_pose_and_skinning` regression imports the real `bow_greeting.fbx`, evaluates nine points across its 4.967-second clip through `AnimationClip::sample_pose_into`, and builds skeleton skin matrices at each sample. All 78-bone poses and matrices were finite, the maximum sampled pose delta was 0.94133, and the maximum global skin-matrix translation was 1.75911 m. The source FBX BLAKE3 hash was unchanged. This demonstrates that parsed FBX keys reach the engine's runtime pose evaluator and produce time-varying transforms; it does not demonstrate mesh deformation or visual playback because this FBX animation-only fixture has no imported geometry or skin weights.

Retarget follow-up: real `bow_greeting.fbx` initially exposed collisions in semantic matching: 77 source tracks collapsed to 15 target tracks because spine/finger bones shared categories. `RetargetProfile` now prefers unique normalized bone-name matches and applies semantic fallback only when a category has exactly one unmatched source and target. A second real-rig issue was that `LeftLeg` means thigh in this FBX hierarchy but shin in Remy's naming. For rigs with one complete foot chain per side, the profile now aligns thigh/shin/foot by hierarchy and reserves those target joints before label fallback. The focused hierarchy regression verifies `LeftLeg -> LeftUpLeg`, `LeftShin -> LeftLeg`, and `LeftFoot -> LeftFoot`. The opt-in real-asset test retargets 63 tracks onto Remy's 68-bone rig, produces finite CPU-skinned vertices, and verifies the source FBX BLAKE3 hash is unchanged.

Retarget playback and contact follow-up (2026-12-11): the live Vulkan capture path accepts `--mandato36-skin-aa --asset <gltf> --animation <fbx>` and displays the imported character over a contact floor. The first capture showed the bow lifting both feet roughly 1.4 m above the floor at 1.24 s. Retargeting now detects planted source feet and bakes the existing two-bone IK solver into mapped thigh/shin tracks at 30 Hz, without shifting the character root. The real-asset CPU test evaluates every 30 Hz baked time and measures a maximum planted-foot target error of 0.03787 m, down from 1.916 m in the initial IK attempt and 0.14503 m with the coarse root correction. Peak displacement of Remy's body vertices is 1.64670 m, down from 3.54428 m with root translation. The live Vulkan capture rendered 24 TAA captures with five skinned draws per frame; visual checks at 1.24 s and 2.48 s show both shoes contacting the floor through the bow and return to standing. Evidence JSON and PNGs are kept outside the repository at `E:\RedDragonEngine-M36-evidence\remy-bow-ik-20261211a`. These checks validate one binary FBX, one rig, and sampled frames; retarget quality and other rig families still need review.

The IK baker only replaces thigh/shin tracks for chains that contain a detected planted phase. `retargeting_does_not_bake_leg_ik_when_clip_has_no_planted_phase` protects raised-foot/swing clips from receiving unnecessary dense IK tracks.

Cross-rig follow-up: the same read-only FBX clip was retargeted to the repository's Zombie GLB (`Armature`, 66 bones), and the largest weighted mesh was CPU-skinned at all 150 30 Hz samples. The mapping retained 61 animation tracks, all vertices were finite, maximum planted-foot error was 0.01894 m, and maximum mesh displacement was 0.73580 m. The opt-in `selected_real_fbx_clip_retargets_to_zombie_rig` regression passes. This adds a second complete target rig but is still a small sample of the available naming and proportion families.

## Support boundary and next work

- The reader imports skeleton transforms and animation curves from Binary FBX. It does not import FBX mesh geometry, skin weights, materials, textures, morph targets, or all possible animation semantics.
- The existing Blender adapter remains the geometry conversion path where Blender is installed. Its output is isolated in temporary storage and cleaned by the importer.
- ASCII FBX files are not covered by this binary reader. The two detected non-binary files need separate format inspection before deciding support.
- FPS is an estimate from key timing and is recorded as such; uneven keys, FBX time modes, and multiple stacks can make a single estimate misleading.
- No humanoid semantic labels, animation graph behavior, or production retargeting quality is inferred from this inventory. Runtime sampling, CPU skinning, and live Vulkan playback of one retargeted clip with baked foot IK are verified; broader rig coverage and production quality review remain open.
- Next M36 work should review live deformation at closer scale, exercise editor playback with a compatible character, and validate hierarchy-aware mapping/IK on additional rig families before extending animation graph coverage.
