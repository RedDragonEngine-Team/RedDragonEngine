# Mandato 36 — Character asset validator report

Status: `PARTIAL`. Validation runs on imported bundles and the new animation checks are connected to the main import path. The validator is diagnostic and does not rewrite user-owned source assets.

## Implemented and exercised

- Mesh structure: empty streams, non-finite vertex data, out-of-range indices, degenerate triangles, zero/non-unit normals, non-manifold edges, UV range, trailing indices, stale bounds, LOD ranges/indices, and degenerate UV tangent frames.
- Skin data: missing/mismatched skin rows, non-finite/negative/out-of-range weights, rows that do not sum to one, and active joint indices outside the bound skeleton palette when exactly one skeleton is present.
- Skeleton: empty/excessive bone count, missing/multiple roots, invalid/self parents, cycles, duplicate/empty names, non-finite root/local transforms, non-normalized bind quaternions, and non-finite or singular inverse-bind matrices.
- Animation: empty clips/tracks (warning), out-of-range bone indices when exactly one skeleton is present, negative/non-finite/duplicate/descending key times, keys past clip duration, non-finite translation/scale, non-finite/non-normalized rotation quaternions, and notifies outside clip duration.
- Import integration: mesh, skeleton, and animation findings are appended to bundle warnings; validation reports preserve errors separately for animation and mesh data. A bundle with clips and a skeleton but no mesh can be valid if its available checks pass.
- The bundle-level `valid` result is false when mesh checks fail, any skeleton diagnostic is present, animation validation reports errors, bindings are ambiguous, required material/texture dependencies are unresolved, or the bundle has no mesh/skeleton/animation payload.
- Ambiguous skin or animation binding with zero/multiple skeletons is reported rather than silently validating palette indices against an arbitrary skeleton; such a bundle is not marked valid until binding is resolvable.
- Regression coverage verifies out-of-range skin joints, malformed key times, an out-of-range track, invalid transform/quaternion/notifies, non-mutation, and a valid animation-only bundle.

## Not yet implemented or not proven

- Explicit mesh-to-skeleton and clip-to-skeleton binding for bundles with multiple rigs.
- Bind pose versus inverse-bind consistency, rest-pose coherence, and T-pose/A-pose comparison.
- Negative/non-uniform bone scale diagnostics and scale/unit/orientation inference beyond a coarse unusually-large mesh extent warning.
- Tangent stream length, finiteness, handedness, and orthogonality checks. Current tangent-frame warning derives from collapsed UV triangle frames; it does not validate imported tangent values.
- Normal winding/orientation correctness, skin weights beyond four influences, joint indices if no unambiguous skeleton is available, and morph-target stream/count/finiteness validation.
- Texture semantic and presence checks are partial: unresolved material texture paths are reported, but shader-specific required maps and image decode/quality are not comprehensively validated.
- Automated safe repairs beyond existing mesh degenerate-triangle handling; no rig or animation data is modified automatically.
- Editor presentation and interactive repair workflow for these diagnostics.
- Full validation of user FBX clip playback, skinned deformation, retargeting quality, bind-pose compatibility, and character assets across all skeleton families.

## Verification

- `cargo test --offline -p engine_assets --lib --bin fbx_animation_inventory`: 54 library tests and 1 scanner test passed, 0 failed.
- `cargo check --offline -p engine_assets --all-targets`: passed.
- `cargo fmt --all -- --check` and `git diff --check`: passed for this change set.
- Tests use synthetic malformed bundles for edge cases; representative real FBX parsing is documented in `MANDATO_36_ANIMATION_IMPORT_REPORT.md`. These checks do not constitute an editor/runtime character showcase or GPU skinning validation.
