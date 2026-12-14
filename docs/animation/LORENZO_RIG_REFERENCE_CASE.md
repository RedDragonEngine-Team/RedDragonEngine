# Lorenzo Rig Reference Case (`Lorenzo_Rig.glb`)

First production character validated and integrated under the **Dragon Humanoid Rig Standard (Advanced)** in RedDragonEngine.

---

## 1. Asset & Origin Summary

| Property | Legacy (`Lorenzo_Meshy75.glb`) | Production (`Lorenzo_Rig.glb`) |
| :--- | :--- | :--- |
| **Role** | Preserved legacy variant (`lorenzo_meshy75`) | Primary protagonist (`mvt.protagonist`) |
| **Project Path** | `Content/Characters/Lorenzo/Lorenzo_Meshy75.glb` | `Content/Characters/Lorenzo/Lorenzo_Rig.glb` |
| **Editable Source** | External legacy archive | External `.blend` (`Lorenzo_Rig.blend`, `84,644,277 B`, kept outside Git) |
| **GLB File Size** | `84,520,184` bytes (`~80.6 MiB`) | `84,512,336` bytes (`~80.6 MiB`) |
| **glTF Generator** | `Khronos glTF Blender I/O v4.5.51` | `Lorenzo Rig / Blender 5.3` |
| **Detected Profile** | `Basic` (`bones=25`, `weighted=23`) | `Advanced` (`bones=55`, `weighted=54`) |
| **Armature Root Scale** | `[0.01, 0.01, 0.01]` (`Armature`) | `[1.0, 1.0, 1.0]` (`Lorenzo_Rig` in meters) |
| **Geometry** | `10,854` verts, `10,000` tris | `10,854` verts, `10,000` tris (`bbox Y: 0.000..1.800 m`) |
| **Max Influences / Vertex** | `4` (normalized `[1.0, 1.0]`) | `4` (normalized `[1.0, 1.0]`, `0` OOB) |
| **IBM Precision** | `0.0000 m` residual | `0.0000 m` residual |
| **Fingers** | `0` finger bones | `30 / 30` weighted phalanges (`9–54` verts per phalanx) |
| **Twist Bones** | `0` twist bones | `2 / 2` weighted distal twists (`LeftForeArmTwist` `340` verts, `RightForeArmTwist` `354` verts) |
| **Material / Textures** | `1` PBR material, `3` embedded PNGs | `1` PBR material (`Material_0`), `3` embedded PNGs (`58 MB`, `17.4 MB`, `8.0 MB`) |
| **Embedded Clips** | `2` (`Running`, `Walking`) | `11` (`Idle`, `Walking`, `Running`, `Sprint`, `Turn_Right_90`, `Jump`, `Land`, `Relaxed_Pose`, `Fist_Test`, `Guitar_Grip`, `Forearm_Twist_Test`) |

### Bone Count Reconciliation (`54` vs `55`)
- The raw glTF `skin.joints` array contains **`54` deformed bones**: `22` core body joints (`Hips`, `Spine`, `Spine1`, `Spine2`, `Neck`, `Head`, `Left/RightShoulder`, `Arm`, `ForeArm`, `Hand`, `UpLeg`, `Leg`, `Foot`, `ToeBase`), **`30` finger phalanges**, and **`2` forearm twist bones**. Every one of the `54` skin joints carries live mesh weights (`54 / 54 weighted`).
- Importing the glTF via `engine_assets::import_gltf*` synthesizes the glTF `skin.skeleton` wrapper node (`Lorenzo_Rig`, `parent = None`, `scale = 1.0`) as bone index `0`, resulting in **`55` runtime `Skeleton::bones` entries (`54` weighted deform joints + `1` armature root container)**.

---

## 2. Startup Bent-Knee Anomaly: Root Causes & Fixes

Multiple interacting runtime, IK, retargeting, and initialization defects combined to bend the character's knees at startup and editor preview:

1. **Capsule Idle Upward Creep (`crates/engine_physics/src/lib.rs`)**:
   - Rapier's `KinematicCharacterController` (`normal_nudge_factor = 1e-4`, `offset = 0.02 m`) nudged the grounded resting capsule upward `+0.1 mm/frame` during stationary `Idle` (`0.2095 -> 0.2182` over 87 frames). Clamped resting upward micro-drift when stationary (`was_grounded && grounded && desired_translation.xz ≈ 0 && desired_translation.y <= 0`).
2. **Foot IK Pelvis Double-Drop (`crates/engine_animation/src/procedural_ik.rs`)**:
   - `FootPlacementIkSolver::solve_onto_poses` computed `lowest_delta = c.ground_y - actor_pos.y` AND also measured `foot_float = anim_foot.y - (c.ground_y + leg_sole_h)`. Because Rapier already hovers `actor_pos.y` by `+0.02 m` (plus any creep), `delta_y` and `foot_float` double-counted the capsule hover (`-2 * Δ`), progressively dropping `hips` and bending knees (`L_bend 7.7° -> 17.2°`, `R_bend 19.1° -> 25.2°`). Fixed by measuring `foot_float` in actor space (`anim_foot.y - (actor_pos.y + leg_sole_h)`) and smoothing airborne `pelvis_offset_y` decay (`0.55 × pelvis_max_speed_m_s`).
3. **Retargeted Ankle/Boot Upward Pitch (`crates/engine_animation/src/retarget.rs`)**:
   - Bind alignment aligned `Lorenzo_Rig`'s `-49.2°` ankle-to-toe vector onto Mixamo `Idle.fbx`'s `-31°` vector, pitching `LeftToeBase` upward `+17°` (`+4.1 cm` toe hover). Stopped limb alignment above `Foot`/`Toe` so feet inherit shin alignment cleanly without toe-up hover.
4. **Spawn / Respawn / PIE Reset Gaps (`engine_runtime`, `engine_editor`)**:
   - Scenes without an explicit `PlayerStart` skipped ground-snap/velocity-zero/`foot_ik` reset on PIE entry; `character_debug::rebind_skeleton_with_mesh_bounds` now recalibrates `bind_ankle_height_m` from actual mesh `min_y` (`sole_h = 0.1879 m` for `Lorenzo_Rig`) and clears cached solver state on spawn, `KeyR` respawn, New Game, and rig hot-swap in editor.
5. **Idle Clip Comparison**:
   - Quantitative audit (`lorenzo_rig_startup_idle_stability_no_bent_knees`) measured `Lorenzo_Rig.glb`'s embedded `Idle` (`2.000 s`) at `raw_knee = 141.65°` (`raw_drop = 0.0345 m`) vs `player_clips.json` `EngineMixamo/Idle.fbx` (`8.333 s`, `52` retargeted tracks incl. `30` fingers) at `raw_knee = 160.66°`, `frame0_ik_knee = 176.56°`, `raw_drop = 0.0060 m`. Keeping `EngineMixamo/Idle.fbx` as production `Idle` preserves upright posture while keeping `Relaxed_Pose`/`Fist_Test`/`Guitar_Grip`/`Forearm_Twist_Test` accessible.

---

## 3. Clip Audit (11 Embedded vs. External `player_clips.json` / `FastRun.glb`)

| Clip | Source | Duration | Retargeted / Total Tracks | Finger Tracks | Twist Tracks | Natural Stride Speed |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `Idle` | Embedded (`Lorenzo_Rig.glb`) | `2.000 s` | `54` | `30` | `2` | `None` (crouched `141.65°` knee) |
| `Walking` | Embedded (`Lorenzo_Rig.glb`) | `1.042 s` | `54` | `30` | `2` | `1.523 m/s` |
| `Running` | Embedded (`Lorenzo_Rig.glb`) | `0.625 s` | `54` | `30` | `2` | `5.257 m/s` |
| `Sprint` | Embedded (`Lorenzo_Rig.glb`) | `0.500 s` | `54` | `30` | `2` | `5.384 m/s` |
| `Turn_Right_90` | Embedded (`Lorenzo_Rig.glb`) | `1.500 s` | `54` | `30` | `2` | `0.725 m/s` |
| `Jump` | Embedded (`Lorenzo_Rig.glb`) | `1.042 s` | `54` | `30` | `2` | `0.364 m/s` |
| `Land` | Embedded (`Lorenzo_Rig.glb`) | `0.750 s` | `54` | `30` | `2` | `1.768 m/s` |
| `Relaxed_Pose` | Embedded (`Lorenzo_Rig.glb`) | `0.042 s` | `54` | `30` | `2` | `None` |
| `Fist_Test` | Embedded (`Lorenzo_Rig.glb`) | `1.250 s` | `54` | `30` | `2` | `None` |
| `Guitar_Grip` | Embedded (`Lorenzo_Rig.glb`) | `0.042 s` | `54` | `30` | `2` | `None` |
| `Forearm_Twist_Test` | Embedded (`Lorenzo_Rig.glb`) | `1.500 s` | `54` | `30` | `2` | `None` |
| `EngineMixamo/Idle.fbx` | External (`player_clips.json`) | `8.333 s` | `52` | `30` | `0` | `None` (upright `160.66°` / frame0 `176.56°`) |
| `EngineMixamo/Standard Walk.fbx` | External (`player_clips.json`) | `1.167 s` | `52` | `30` | `0` | `1.567 m/s` |
| `FastRun.glb` | Companion glTF (`assets/characters/remy/FastRun.glb` -> packaged `Content/Animations/FastRun.glb`) | `0.567 s` | `52` | `30` | `0` | `4.922 m/s` |
| `Salvo/run_sprint.fbx` | External (`player_clips.json`, downgraded to `Jog` by `preserve_fast_run`) | `5.967 s` | `50` | `30` | `0` | `2.017 m/s` |
| `EngineMixamo/Jump.fbx` | External (`player_clips.json`) | `0.867 s` | `52` | `30` | `0` | `4.169 m/s` |

### Twist & Finger Integration Rules Verified
- **Fingers**: All `30` phalanges receive weights (`9–54` verts each) and retarget cleanly on Mixamo clips; `Fist_Test` curls `LeftHandIndex2` cleanly (`> 20°`), `smooth_weights_preserving_fingers` avoids blurring finger digits, and `apply_optional_finger_fallback` preserves authored finger keys while applying neutral hand fallbacks if an external clip lacks finger channels.
- **Distal `ForeArmTwist`**: Placed as distal child leaf under `ForeArm` (`~70%` along forearm). When a clip already keys twist bones (`Forearm_Twist_Test`, `Idle`), procedural twist yields cleanly (`< 0.05°` diff — zero double-twist). When an external clip omits twist keys (`0` twist tracks), `apply_twist_and_anatomical_constraints` drives `ForeArmTwist` monotonically at `+0.5 × residual hand twist`.

---

## 4. Automated Validation Results
- `engine-cli validate-rig Lorenzo_Rig.glb --profile advanced`: **`PASS`** (`detected=Advanced`, `bones=55 (weighted=54)`, `fingers=30/30`, `twists=2/2`, `facial=0`, `max_inf=4`, `ibm_err=0.0000m`, `height=1.80m`, `errs=0`, `warns=0`).
- **RTX 3060 CPU vs GPU Skinning Parity (`a03_gpu`)**: `86,832` skinned test vertices across 8 poses — LBS max diff `0.0038 mm`, DQS max diff `0.0087 mm`, `0 NaN`.
- **Unit & Integration Suites**: `engine_animation` (`50/50`), `engine_physics` (`59/59`), `engine_assets` (`81/81`), `locomotion_refinement_suite` (`12/12` across all 12 character GLBs including `Lorenzo_Rig` and `Lorenzo_Meshy75`).

---

## 5. Known Residual Limitations
- `Lorenzo_Rig.glb` is `84.51 MB` largely due to high-resolution embedded PNG textures (`58 MB` base color); texture compression / KTX2 optimization was out of scope for this rig mandate.
- No facial deform bones (`Jaw`/`LeftEye`/`RightEye`) or morph targets are authored on `Lorenzo_Rig.glb` (`facial = 0`), placing it cleanly at **Dragon Humanoid Advanced** (not *Cinematic*).
- Advanced dual-hand procedural guitar fret/picking finger retargeting remains deferred to future guitar-grip milestones.
