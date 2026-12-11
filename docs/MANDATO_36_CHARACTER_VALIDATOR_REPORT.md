# Mandato 36 — Character asset validator report

Status: `PARTIAL`. Validation runs on imported bundles and the new animation checks are connected to the main import path. The validator is diagnostic and does not rewrite user-owned source assets.

## Implemented and exercised

- Mesh structure: empty streams, non-finite vertex data, out-of-range indices, degenerate triangles, zero/non-unit normals, non-manifold edges, UV range, trailing indices, stale bounds, LOD ranges/indices, and degenerate UV tangent frames.
- Vertex attributes: tangent stream length, non-finite values, approximate ±1 handedness and orthogonality to vertex normals; optional UV1 length/finiteness; morph-target delta stream lengths and finiteness. Missing optional streams remain allowed; present malformed streams are reported without modifying the mesh.
- Skin data: missing/mismatched skin rows, non-finite/negative/out-of-range weights, rows that do not sum to one, and active joint indices outside the bound skeleton palette when exactly one skeleton is present.
- Bind pose: evaluates CPU LBS with each bound skeleton's local bind pose and compares the resulting vertices with authored positions. The glTF importer rebuilds inconsistent inverse-bind matrices in memory from the joint hierarchy only when all affected meshes then pass `max(5 mm, 1% of mesh AABB diagonal)`; the original file is never changed. The bundle validator warns and marks the bundle invalid if any discrepancy remains.
- Skeleton: empty/excessive bone count, missing/multiple roots, invalid/self parents, cycles, duplicate/empty names, non-finite root/local transforms, non-normalized bind quaternions, non-finite or singular inverse-bind matrices, and near-zero, negative, or non-uniform local bind scales.
- Animation: empty clips/tracks (warning), out-of-range bone indices when exactly one skeleton is present, negative/non-finite/duplicate/descending key times, keys past clip duration, non-finite translation/scale, non-finite/non-normalized rotation quaternions, and notifies outside clip duration.
- Import integration: mesh, skeleton, and animation findings are appended to bundle warnings; validation reports preserve errors separately for animation and mesh data. A bundle with clips and a skeleton but no mesh can be valid if its available checks pass.
- The bundle-level `valid` result is false when mesh checks fail, any skeleton or bind-pose diagnostic is present, animation validation reports errors, bindings are ambiguous, required material/texture dependencies are unresolved, or the bundle has no mesh/skeleton/animation payload.
- Ambiguous skin or animation binding with zero/multiple skeletons is reported rather than silently validating palette indices against an arbitrary skeleton; such a bundle is not marked valid until binding is resolvable.
- Regression coverage verifies out-of-range skin joints, bind-pose displacement detection, malformed key times, an out-of-range track, invalid transform/quaternion/notifies, non-mutation, and a valid animation-only bundle.

## Not yet implemented or not proven

- T-pose/A-pose comparison and broader bind-pose repair validation across additional asset families.
- Validation and possible repair of bind-pose discrepancies across additional asset families; T-pose/A-pose comparison.
- Scale/unit/orientation inference beyond the new local bone-scale warnings and the coarse unusually-large mesh extent warning.
- Normal winding/orientation correctness, skin weights beyond four influences, joint indices if no unambiguous skeleton is available, and material-to-mesh semantic requirements.
- Texture semantic and presence checks are partial: unresolved material texture paths are reported, but shader-specific required maps and image decode/quality are not comprehensively validated.
- Automated safe repairs beyond existing mesh degenerate-triangle handling; no rig or animation data is modified automatically.
- Editor presentation and interactive repair workflow for these diagnostics.
- Full validation of user FBX clip playback, skinned deformation, retargeting quality, bind-pose compatibility, and character assets across all skeleton families.

## Verification

- `engine_assets` validator synthetic regressions: passed for corrupt tangent, UV1 and morph streams; negative/non-uniform bone scales; skin palettes; bind-pose displacement; malformed animation timing and transforms. The Remy import regression checked all seven mesh parts: tangent counts match vertex counts, tangent/UV1/morph values are finite and scale diagnostics are clear.
- Opt-in `selected_real_gltf_skin_binding_and_animation_are_consistent` against `fsb_operator.glb`: passed; repairs all 27 weighted parts, preserves every source mesh to under 0.0001 m in bind pose, retains clip deformation (0.2283 m maximum over 13 samples), and leaves no bind-pose validation warnings. The fixture's source file remains read-only.
- The same real `fsb_operator.glb` fixture now checks tangent stream lengths/finiteness and optional UV1/morph streams on all 27 retained weighted parts; all structural checks pass.
- Cross-asset opt-in regression `selected_real_gltf_bind_pose_repair_fixture_set_preserves_source`: passed on `mac10.glb` (5/5 weighted meshes repaired) and `base_mesh.glb` (27/27). CPU-LBS bind-pose measurements passed for every weighted mesh, no validation warnings remained, and BLAKE3 source hashes were unchanged.
- The latest full `engine_assets` suite run had 53 passing and three existing DragonVault environment/data failures; the validator and repair changes also passed targeted synthetic, Remy, and opt-in real-fixture tests.
- `cargo fmt --all -- --check` and `git diff --check`: passed for this change set.
- Tests use synthetic malformed bundles for edge cases; representative real FBX parsing is documented in `MANDATO_36_ANIMATION_IMPORT_REPORT.md`. These checks do not constitute an editor/runtime character showcase or GPU skinning validation.
