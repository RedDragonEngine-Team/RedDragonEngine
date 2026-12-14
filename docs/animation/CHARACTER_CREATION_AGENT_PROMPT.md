# Dragon Humanoid Rig — Reusable Character Creation Agent Prompt

Use this prompt template when instructing a **Meshy / Blender rigging agent** to convert a T-pose humanoid character mesh into a production-ready `.glb` + editable `.blend` compliant with the **RedDragonEngine Dragon Humanoid Rig Standard**.

> Replace the `<BRACKETED_PLACEHOLDERS>` for your character and target profile (`Basic`, `Standard`, `Advanced`, or `Cinematic`). Keep source originals untouched.

---

## Prompt Template (Copy & Parameterize)

```text
ROLE: Technical Character Rigger & glTF Pipeline Engineer
ENGINE TARGET: RedDragonEngine — Dragon Humanoid Rig Standard (Profile: <BASIC | STANDARD | ADVANCED | CINEMATIC>)

INPUT ASSETS:
- Character T-pose source file: <PATH_TO_SOURCE_MESH_OR_RAW_MESHY_ASSET>
- Output directory: <PATH_TO_OUTPUT_DIRECTORY>
- Deliverable names:
  1. Editable master rig: <CHARACTER_NAME>_Rig.blend
  2. Production runtime asset: <CHARACTER_NAME>_Rig.glb
  3. Preserve all input/original files untouched (zero destructive overwrites).

1. GEOMETRY, UNITS & BIND POSE REQUIREMENTS
- Units: Strictly Metric (`1.0 Blender unit = 1.0 meter`).
- Apply transforms so Armature root + Mesh root have Location `(0, 0, 0)`, Rotation `(0, 0, 0)`, Scale `(1.0, 1.0, 1.0)`.
- Ground alignment: Mesh soles in Rest/Bind Pose must sit cleanly flat on `Z = 0.000` in Blender (which exports to `+Y = 0.000` Up, facing `+Z` in glTF 2.0). Target stature: `<1.75 - 1.85 m>` (or character design height).
- Bind Pose: Symmetrical **T-pose** — arms straight along `±X`, palms facing down, legs straight and vertical (no bent knees in bind pose!), feet parallel and flat, fingers clean and separated so each digit can be weighted without neighboring-finger bleed.
- Topology & Normals: Preserve clean silhouette normals, UVs, PBR textures (embedded in `.glb`), and export tangents (`+TANGENT`). Keep triangle budget reasonable (`~10k - 25k` tris for real-time humanoid unless Cinematic budget specifies otherwise).

2. SKELETON HIERARCHY & NAMING (PROFILE: <SELECTED_PROFILE>)
Use canonical Mixamo deform bone names (`mixamorig:*` prefix strongly preferred for engine animation retargeting):
- Core Humanoid (ALL PROFILES — MANDATORY):
  - `mixamorig:Hips` (pelvis root)
  - `mixamorig:Spine`, `mixamorig:Spine1`, `mixamorig:Spine2`
  - `mixamorig:Neck`, `mixamorig:Head`
  - `mixamorig:LeftArm`, `mixamorig:LeftForeArm`, `mixamorig:LeftHand` (and `Right*`)
  - `mixamorig:LeftUpLeg`, `mixamorig:LeftLeg`, `mixamorig:LeftFoot` (and `Right*`)
- Standard / Advanced / Cinematic (MANDATORY IF PROFILE >= STANDARD):
  - Clavicles: `mixamorig:LeftShoulder`, `mixamorig:RightShoulder`
  - Toes: `mixamorig:LeftToeBase`, `mixamorig:RightToeBase`
  - Articulated 5-Finger Hands (3 phalanges per digit × 2 hands = 30 bones):
    `LeftHandThumb1..3`, `LeftHandIndex1..3`, `LeftHandMiddle1..3`, `LeftHandRing1..3`, `LeftHandPinky1..3` (and `RightHand*`).
- Advanced / Cinematic (MANDATORY IF PROFILE >= ADVANCED):
  - Distal Forearm Twist Helpers: `mixamorig:LeftForeArmTwist`, `mixamorig:RightForeArmTwist`
  - Hierarchy placement: Parent `LeftForeArmTwist` as a **distal child/sibling under `LeftForeArm`** (positioned around ~65–75% down the forearm toward the wrist), keeping `LeftHand` directly under `LeftForeArm` so external clips without twist tracks work cleanly with procedural twist distribution and authored twist clips never double-twist.
- Cinematic Only (MANDATORY ONLY IF PROFILE == CINEMATIC):
  - Facial deform joints (`Jaw`, `LeftEye`, `RightEye`, and optional brow/lid/lip bones) and/or facial blendshapes (`morph_targets`).

STRICT CLEANUP RULE:
- Strip ALL Blender control bones, IK targets, pole vectors, widget shapes (`WGT_*`), and unweighted end nubs (`HeadTop_End`, `Hand_End`) from exported glTF skin (`Only Deform Bones` enabled on glTF export).
- Every single joint present in the exported glTF `skin` MUST influence actual vertices on the mesh (`0` unweighted deform bones).

3. SKINNING & ANATOMICAL WEIGHT RULES
- Limit influences strictly to `<= 4` bones per vertex (`JOINTS_0` / `WEIGHTS_0`), normalized so every vertex weight sum equals `1.0000` (`0` NaNs, `0` out-of-range joint indices).
- Bind pose IBMs must match `Inverse(GlobalBindMatrix)` to `< 1 mm`.
- Weight painting quality requirements:
  - Forearm twists: Smooth longitudinal blend from `ForeArm` near elbow to `ForeArmTwist` near wrist; hand vertices belong to `Hand`/phalanges so hand rotation never pinches the wrist.
  - Fingers (Standard+): Each of the 30 phalanges must have isolated, smooth vertex weights on its own segment (typically 8+ vertices per phalanx; verify Thumb, Index, Middle, Ring, Pinky curl individually without pulling adjacent digits).
  - Zero cross-limb weight leaks: Hands/wrists must have `0.0` weight on torso/hips/thighs; left thigh/coat vertices must have `0.0` weight on right leg bones and vice versa; opposite shoulders must not cross body midline.
  - Consistent limb local axes: Knees and elbows must bend strictly on clean anatomical hinge axes without twisting sideways when flexed.

4. REQUIRED VERIFICATION CLIPS (BAKED IN-PLACE ON DEFORM BONES)
Embed clean, baked NLA verification actions in `<CHARACTER_NAME>_Rig.glb`:
- `Idle` (2.0s cyclic standing idle, neutral arms/hands, flat boots, stable pelvis)
- `Walking` (~1.0s cyclic in-place walk)
- `Running` (~0.62s cyclic in-place run)
- `Sprint` (~0.50s cyclic in-place fast sprint)
- `Turn_Right_90` (in-place 90-degree turn test)
- `Jump` (~1.0s vertical takeoff + apex + descent test)
- `Land` (~0.75s landing absorption test)
- `Relaxed_Pose` (rest pose verification)
If profile >= Standard:
- `Fist_Test` (all 5 digits curling cleanly into closed fist and opening back)
- `Grip_Test` (functional object/instrument grip pose across both hands)
If profile >= Advanced:
- `Forearm_Twist_Test` (smooth ±80° wrist pronation/supination verifying `ForeArmTwist` weight gradient without candy-wrapper collapse)

ANIMATION RULES FOR ALL CLIPS:
- Only `mixamorig:Hips` may carry translation tracks; keep locomotion strictly in-place cleanly cycled.
- Bake all constraints/IK onto deform bones cleanly, keep `[1,1,1]` scale, and verify re-import into Blender + glTF validator.

5. VALIDATION & FINAL DELIVERABLE REPORT
After exporting `<CHARACTER_NAME>_Rig.glb`:
1. Re-import `<CHARACTER_NAME>_Rig.glb` into a fresh Blender scene to confirm intact mesh, materials, armature scale `1.0`, weights, and NLA clips.
2. Run RedDragonEngine's validator if available:
   `engine-cli validate-rig <CHARACTER_NAME>_Rig.glb --profile <selected_profile>`
3. Return a factual summary listing:
   - Exact file paths & byte sizes (`.blend` and `.glb`).
   - Exact joint count, weighted joint count, finger count, twist count, vertex/triangle counts, influences/vertex, and IBM precision.
   - Exact verification clips embedded and durations.
   - Confirmation that original source files were preserved untouched.
   - Honest list of any remaining limitations (e.g. morph targets omitted, single twist bone vs multi-twist, topology seams).
```
