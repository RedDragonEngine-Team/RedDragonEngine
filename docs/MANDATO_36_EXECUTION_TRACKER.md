# Mandato 36 — Execution Tracker

Status as of 2026-12-11. Work is in progress; states describe verified work only.

## Baseline and current milestone

- Starting commit: `1381a9e1238d794292d32f3ec57a60376253e79f` (`main`, equal to `origin/main` at audit).
- Initial working tree: clean except for the pre-existing untracked `Saved/DragonVault/` and `docs/docs-35-mandato.zip`.
- M35 continuation verified against `docs/MANDATO_35_PREVIOUS_COMMIT_VERIFICATION.md` and the M35 reports.
- M35 optimizations and the separate `Metallari vs Truzzi` game repository remain outside the changes in this milestone.
- Local modifications made for M36 are limited to reusable engine code and evidence under `docs/`.

## Verified workstreams

| Workstream | State | Evidence |
|---|---|---|
| WS00 — repository continuity and baseline | `IMPLEMENTED_AND_TESTED` | `MANDATO_36_INITIAL_AUDIT.md` |
| WS02 — hardware and storage inventory | `IMPLEMENTED` | `MANDATO_36_INITIAL_AUDIT.md`; Vulkan and memory details are recorded with capture limits |
| WS03 — refreshed asset inventory | `IMPLEMENTED_AND_TESTED` | `benchmarks/mandato36/Assets/user_asset_inventory_m36.json`, `MANDATO_36_ASSET_INVENTORY.md` |
| WS05 — Binary FBX animation-only import fallback and temporary conversion output | `IMPLEMENTED_AND_TESTED` | `engine_assets::fbx_stl_loader`; real-asset fixture test recorded in `MANDATO_36_CHARACTER_IMPORT_REPORT.md`; all 5,468 user FBX files scanned natively |
| WS03/WS05 — structural Binary FBX animation inventory | `IMPLEMENTED_AND_TESTED` | `benchmarks/mandato36/Assets/fbx_animation_inventory_m36.json`; parser tests, full read-only scan, and Euler rotation-order diagnostics |
| WS06 — skeleton validation diagnostics | `IMPLEMENTED_AND_TESTED` | `engine_assets::interchange::validate_skeleton`; regression test covers duplicate names, cycles and non-finite inverse bind data |
| WS06 — integrated character mesh/animation validation | `PARTIAL` | `MANDATO_36_CHARACTER_VALIDATOR_REPORT.md`; checks skin palettes, clip data, bind-pose CPU-LBS, tangent/UV1/morph streams, and suspicious local bone scales; importer rebuilt palettes across three real GLBs (`fsb_operator.glb`, `mac10.glb`, `base_mesh.glb`) with unchanged source hashes; T/A-pose comparison, broader scale/unit inference, normal orientation, and editor workflow remain open |
| WS74 — automated baseline | `IMPLEMENTED_AND_TESTED` | `benchmarks/mandato36/Validation/cargo_test_workspace.log`: 715 passed, 0 failed, 25 ignored; workspace debug profile. `engine_assets`: 53 passed. |
| WS07-WS13 - live raster AA capture, reactive translucency, and temporal baseline | `PARTIAL` | `MANDATO_36_ANTI_ALIASING_REPORT.md`; live Vulkan Native/FXAA/TAA captures, 24-frame camera/object motion, translucent reactive draws, and same-view quality/temporal metrics. Character material masks, production quality sign-off, and motion-compensated analysis remain open |
| WS05/WS06/WS28/WS29 - glTF mesh-to-skeleton binding | `IMPLEMENTED_AND_TESTED` | `MANDATO_36_CHARACTER_IMPORT_REPORT.md`; Remy regression plus opt-in real `fsb_operator.glb` fixture: 27/27 skinned meshes bound, joint indices checked, 0.2045 m max sampled CPU deformation |
| WS05/WS06/WS28/WS29 - multi-skeleton glTF animation routing | `IMPLEMENTED_AND_TESTED` | `MANDATO_36_CHARACTER_IMPORT_REPORT.md`; all 27 weighted meshes bound, 27 skeleton-specific clips generated, clip track indices validated against each skeleton on `fsb_operator.glb` |
| WS05/WS28/WS29 - native FBX runtime pose sampling | `PARTIAL` | `MANDATO_36_ANIMATION_IMPORT_REPORT.md`; real `bow_greeting.fbx` clip evaluated at 9 times through `AnimationClip::sample_pose_into`, producing finite 78-bone poses and skin matrices with measurable motion; visual skinned playback and coordinate-space compatibility remain open |
| WS05/WS28/WS29 - native FBX retargeting onto skinned characters | `PARTIAL` | `MANDATO_36_ANIMATION_IMPORT_REPORT.md`; normalized unique-name and hierarchy-aware leg mapping; real `bow_greeting.fbx` retargeted to Remy (68 bones, 0.03787 m max contact error) and Zombie (66 bones, 0.01894 m), with 30 Hz CPU skinning and 24 live Vulkan TAA captures on Remy; other rig families and production quality remain open |
| WS09/WS10/WS11/WS20/WS28/WS29 - real skinned character parts in live raster TAA | `PARTIAL` | `MANDATO_36_CHARACTER_IMPORT_REPORT.md`; runnable `--mandato36-skin-aa` path, all 27 parts and 27 rigs uploaded with source materials, 24 live Vulkan captures with 26 opaque skinned draws plus one translucent/reactive draw each; missing ancestor and inconsistent inverse-bind matrices repaired in memory, detached part gone, maximum vertex displacement reduced to 0.2734 m; material/deformation quality and broader asset validation remain open |
| WS14–WS19 — virtual geometry, visibility, texture streaming and dynamic RTX | `PARTIAL` | Existing M35 systems audited; no M36 completion claim |
| WS20–WS79 — character, animation, tools, demos and extended validation | `PARTIAL` | Existing M35 systems and newly found FBX workload are being assessed; no production validation claim |

## Constraints and next actions

- `D:\\materiale-per-engine` is an input-only asset source. The inventory reads and hashes files without editing them; engine conversion output now goes under the system temporary directory.
- Do not commit `Saved/DragonVault/`, the M35 zip, or user-owned assets.
- The native FBX scan distinguishes moving clips from keyed static poses: 4,364 clips met the temporal-motion criteria, 1,096 had keyed but static/pose curves, 6 had a skeleton without animation, and 2 were not Binary FBX. See `MANDATO_36_ANIMATION_IMPORT_REPORT.md` for limits.
- Binary FBX local rotations now honor all six Euler orders; the full asset set has 250 non-default Euler-order nodes and no SphericXYZ/unknown-order nodes. Those non-default orders are present only in a no-animation asset in the current inventory, so animated use is still unverified.
- Next: review the retargeted Remy deformation at closer scale and validate hierarchy-aware mapping/IK on additional rigs; validate character material/presentation quality; extend AA with motion-compensated analysis and validation-layer-enabled runs; enable Vulkan validation for representative live workloads.
- Required final reports and GPU/runtime validation are not complete. No soak-test or end-to-end status is claimed here.
- `cargo fmt --all -- --check` and `git diff --check` pass. Targeted Clippy completed successfully; it reports pre-existing warnings across `engine_core`, `engine_animation` and `engine_assets`, with no warning in the new FBX importer path or the new skeleton diagnostic block.
