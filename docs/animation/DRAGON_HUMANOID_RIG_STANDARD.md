# Dragon Humanoid Rig Standard (RedDragonEngine)

Official specification for humanoid skeletal characters, skinning, animations, export workflows, and automated validation in **RedDragonEngine**.

> **Design Principle — Capability Profiles, Not Fixed Bone Counts**  
> Profiles are defined by **anatomical and pipeline capabilities**, never by requiring a single fixed bone count (for example, `54` bones is a typical *Advanced* humanoid layout with 30 finger phalanges and 2 forearm twists, not a universal engine requirement).

---

## 1. Capability Profiles

Every imported humanoid skeleton is classified by its anatomical capabilities and validated against either its auto-detected tier or an explicitly requested target profile (`--profile basic|standard|advanced|cinematic`).

| Capability / Feature | **Basic** | **Standard** | **Advanced** | **Cinematic** |
| :--- | :--- | :--- | :--- | :--- |
| **Core humanoid chain** (Hips, Spine, Chest/Spine2, Neck, Head, Upper/Lower Arms, Hands, Thighs, Shins, Feet) | **Mandatory** | **Mandatory** | **Mandatory** | **Mandatory** |
| **Clavicles** (`LeftShoulder` / `RightShoulder`) | Optional | **Mandatory** | **Mandatory** | **Mandatory** |
| **Articulated spine** (`Spine` + `Spine1` + `Spine2`) | Minimum `Spine` + chest | Recommended (3-bone) | **Mandatory** (multi-segment) | **Mandatory** |
| **Feet & toes** (`LeftToeBase` / `RightToeBase`) | Optional | **Mandatory** | **Mandatory** | **Mandatory** |
| **Articulated hands** (5 digits × 3 phalanges per hand, weighted) | Optional (mitigated gracefully if absent) | **Mandatory** (≥20 weighted finger bones; 30 nominal) | **Mandatory** (30 weighted finger bones recommended) | **Mandatory** (detailed phalanges + palm) |
| **Limb twist bones** (e.g., `LeftForeArmTwist` / `RightForeArmTwist`, optional upperarm/thigh twists) | Optional | Recommended | **Mandatory** (weighted forearm twists) | **Mandatory** (multi-segment limb twists recommended) |
| **Sockets & equipment attachments** (`RightHand`, `LeftHand`, `Spine2`, `Head`) | **Mandatory** | **Mandatory** | **Mandatory** | **Mandatory** |
| **Facial joints** (`Jaw`, `LeftEye`, `RightEye`, brow/lip bones) | Optional | Optional | Optional | **Mandatory** (jaw/eye or equivalent facial rig) |
| **Morph targets / blendshapes** | Optional | Optional | Optional | Recommended (mandatory if facial joints omitted) |
| **Primary Engine Solvers** | Two-bone limb IK, Pelvis stabilization, Foot placement IK, Wrist/shoulder protection | All Basic + per-digit finger retargeting & neutral hand fallbacks | All Standard + procedural distal forearm twist follow & interaction sockets | All Advanced + morph facial controller & eye/look-at channels (*advanced cinematic lip/pupil layers planned*) |

> **Backward Compatibility Guarantee**: A **Basic** rig lacking fingers or twist bones MUST pass validation under `auto` or `basic` profiles without errors. Optional channels missing on simpler rigs degrade cleanly instead of inventing non-existent joints.

---

## 2. Section A — Model Specifications

| Property | Mandatory | Recommended | Notes / Pitfalls |
| :--- | :--- | :--- | :--- |
| **Format** | `.glb` / `.gltf` 2.0 for characters | Single self-contained binary `.glb` | `.fbx` is supported primarily for external animation clips (`player_clips` / retarget library). |
| **Units & Scale** | Metric scale: `1.0 unit = 1.0 meter` at exported runtime transform | Root node + Armature node local scale `[1.0, 1.0, 1.0]`; human height `1.65 m – 1.95 m` (`1.80 m` nominal) | Legacy `0.01` cm→m armature scaling (`scale = [0.01, 0.01, 0.01]`) is supported by importers/retargeters but generates precision pitfalls and is **not recommended** for new characters. |
| **Coordinate System** | Right-handed `+Y` up (glTF 2.0 standard) | Character facing `+Z` (glTF forward), standing cleanly with soles at `Y = 0.000 m` | Never bake scene offsets or sunken/floating foot offsets below `Y = 0`. |
| **Reference Bind Pose** | Clean symmetrical **T-pose** (or documented clean **A-pose**) | Symmetrical **T-pose**: arms horizontal (`+X` / `-X`), palms down (`-Y`), fingers straight & slightly separated, thumbs natural, legs vertical & shoulder-width | Bent knees, asymmetry, or collapsed/intersecting fingers in bind pose degrade retargeting and Foot IK ground calibration. |
| **Materials & Textures** | Valid glTF PBR (`baseColor`, `metallicRoughness`, `normal`) with finite UVs in `[0, 1]` | Embedded PNG/JPEG (`≤ 4K` base color, `≤ 2K` normal/ORM) with single material slot where possible | Duplicate split vertices without shared skin weights cause visible seams during deformation. |
| **Normals & Tangents** | Finite unit normals, outward winding | Smooth weighted normals + exported glTF tangents (`TANGENT` attribute) | Missing tangents force runtime Mikktspace/tangent fallback; zero normals break shading. |
| **Topology** | Manifold or cleanly closed seams; edge loops on deformation rings | `2–3` edge loops at shoulders, elbows, wrists, hips, knees, ankles, and each finger knuckle; quad-dominant before glTF triangulation | `8k–25k` triangles nominal for real-time hero characters; keep silhouette edges cleanly beveled around boots/soles. |
| **Hands & Fingers** | Splayed non-overlapping digits matching bind orientation | Distinct edge loops per MCP/PIP/DIP joint; thumb angled ~35–45° away from palm plane | Collapsed meshes where index/middle/ring/pinky share fused triangles cannot paint isolated digit weights. |

---

## 3. Section B — Skeleton Specifications

### B.1 Supported Naming Conventions
RedDragonEngine normalizes prefixes (`mixamorig:`, `Armature|`, namespaces) and resolves semantic joints case-insensitively across:
1. **Mixamo Standard** (Preferred): `mixamorig:Hips`, `mixamorig:Spine`, `mixamorig:Spine1`, `mixamorig:Spine2`, `mixamorig:Neck`, `mixamorig:Head`, `mixamorig:LeftShoulder`, `mixamorig:LeftArm`, `mixamorig:LeftForeArm`, `mixamorig:LeftForeArmTwist`, `mixamorig:LeftHand`, `mixamorig:LeftHandThumb1..3`, `Index1..3`, `Middle1..3`, `Ring1..3`, `Pinky1..3`, `mixamorig:LeftUpLeg`, `LeftLeg`, `LeftFoot`, `LeftToeBase`, plus mirrored `Right*`.
2. **Blender / Suffix Variants**: `.L`/`.R`, `_L`/`_R` (supported by semantic classifier and socket lookup; Mixamo prefixes remain canonical for clip interoperability).

### B.2 Hierarchy & Anatomical Roles

```
<RigRoot> (scale [1,1,1], identity at origin)
└── Hips (pelvis root; ONLY joint allowed non-trivial animated translation / Root Motion)
    ├── Spine ─► Spine1 ─► Spine2 ─► Neck ─► Head ─► [Optional: Facial (Jaw, LeftEye, RightEye)]
    │                        ├── LeftShoulder ─► LeftArm ─► LeftForeArm ─► LeftHand ─► [Fingers: 5×3]
    │                        │                                  └─ LeftForeArmTwist (distal sibling under LeftForeArm, weighted near wrist)
    │                        └── RightShoulder ─► RightArm ─► RightForeArm ─► RightHand ─► [Fingers: 5×3]
    │                                                           └─ RightForeArmTwist (distal sibling under RightForeArm, weighted near wrist)
    ├── LeftUpLeg ─► LeftLeg ─► LeftFoot ─► LeftToeBase
    └── RightUpLeg ─► RightLeg ─► RightFoot ─► RightToeBase
```

### B.3 Channel Classification (WS05)
Every bone in a skeleton falls into one of six channel classes (`engine_animation::rig_standard::BoneChannelClass`):
1. **CoreRequired**: Must exist on every humanoid (`Hips`, `Spine`, chest/upper-spine, `Neck`, `Head`, limbs, hands, feet).
2. **ProfileOptional**: Expected from Standard onward (`LeftShoulder`/`RightShoulder`, `LeftToeBase`/`RightToeBase`).
3. **FingerPhalanx**: `Thumb/Index/Middle/Ring/Pinky` (`1..3` or `4`). Used when present and weighted; never fabricated for Basic rigs.
4. **TwistBone**: Forearm/upperarm/thigh/calf twist helpers (`ForeArmTwist`, `ArmTwist`, etc.).
5. **Facial**: `Jaw`, `Eye`, `Lip`, `Brow`, `Eyelid`, `Tongue`, `Cheek`, etc.
6. **Accessory / NonExportableControl**: Cloth/cape/hair chains (`Accessory`); Blender IK poles, FK targets, root widgets, bone shapes (`NonExportableControl` — MUST be stripped on export!).

> **Important Hierarchy Note on Twist Bones**:  
> Do **not** place `Hand` as a child of `ForeArmTwist` if `ForeArmTwist` sits as a sibling leaf under `ForeArm`. RedDragonEngine treats `ForeArmTwist` as a **distal weighted child/sibling under `ForeArm`** whose local axial roll follows **+0.5 × residual hand axial twist** (only when the active clip does not already animate `ForeArmTwist` directly). Putting `Hand` *under* `ForeArmTwist` while also running procedural twist requires strict serial roll splitting and risks double-rotation if mixed with external clips.

---

## 4. Section C — Skinning Specifications

1. **Bind Pose & Inverse Bind Matrices (IBMs)**:
   - Every joint must have finite translation, unit-normalized rotation, and positive non-degenerate scale in `[0.5, 2.0]` (ideally `1.0`).
   - `IBM[i] * GlobalBind[i]` must match identity within `< 0.005 m` (`5 mm`) translational residual (`< 0.001 m` target).
2. **Vertex Weights**:
   - **Mandatory**: Positive sum normalized to `1.0 ± 0.005` on every vertex; `0` out-of-range joint indices; `0` `NaN`/`Inf` coordinates or weights.
   - **Influences per vertex**: Maximum **4 influences/vertex** in primary glTF `JOINTS_0`/`WEIGHTS_0` (**Recommended**). Secondary `JOINTS_1`/`WEIGHTS_1` (up to 8) are parsed on CPU, while GPU shaders support standard 4-influence skinning natively (**Not Yet Supported on GPU: 8-influence hardware shader parity**).
3. **LBS vs. DQS**:
   - Runtime supports both **Linear Blend Skinning (LBS)** and **Dual Quaternion Skinning (DQS)**.
   - Characters must pass both LBS and DQS parity without `NaN`s, exploding vertices, or collapsed volume on joints. DQS preserves elbow, shoulder, wrist, and knee volume best under strong axial pronation/supination.
4. **Weight Painting Rules & Pitfalls to Avoid**:
   - **Forearm Twist Gradient**: `ForeArm` carries `100%` near the elbow transitioning smoothly to `LeftForeArmTwist`/`RightForeArmTwist` toward the wrist; `LeftHand`/`RightHand` begins strictly past the wrist crease so forearm twist does not shear the palm, and hand roll does not pinch the wrist.
   - **Zero Dead Deform Bones**: Every deform bone in the exported skin (especially all 30 finger bones and twist bones) must drive actual vertices (`weighted_joint_count`). Unused leaf helpers (`HeadTop_End`, empty control bones) pollute skinning diagnostics and should be stripped before export unless purposefully serving as empty sockets.
   - **No Cross-Limb Leaks**: Hands must never carry residual weights on hip/thigh/skirt vertices; opposite shoulders/arms must never leak across the chest midline; left thigh must not pull right thigh coat hem vertices.
   - **Anatomical Knee / Elbow Bend Axes**: Thigh/shin and upperarm/forearm chains should share a clean sagittal/hinge plane in T-pose so two-bone IK pole vectors remain coplanar and avoid sideways knee wobble or hyperextension.

---

## 5. Section D — Animation Specifications

1. **In-Place Locomotion**: `Idle`, `Walk`, `Run`, `Sprint`, `Turn_*`, `Jump`, `Land` clips MUST be authored **in-place** (horizontal root/hips X/Z zeroed or cleanly cycled around origin) with world displacement driven by gameplay physics/movement profiles.
2. **Root Motion**: Only `Hips` should carry keyframed translation curves. Never animate scale curves away from `(1, 1, 1)` on skeleton joints. Never apply cumulative vertical Y offset to `Hips` in `Idle` or ground cycles.
3. **Looping Continuity**: First and last frames of cyclic clips (`Idle`, `Walk`, `Run`, `Sprint`) must match pose cleanly (pose-distance close, quaternion hemisphere aligned without `q -> -q` antipodal flips).
4. **Frame Rate & Sampling**: `24 fps`, `30 fps`, or `60 fps` cleanly baked to linear/sampled keyframes; avoid 1-frame spikes unless explicitly marking a static pose (`Relaxed_Pose`, `Guitar_Grip` at `>= 1` frame).
5. **Natural Speed Alignment**: Stride speed computed from ankle foot-plant excursion must align with the movement tier (walk ~1.3–1.8 m/s, jog ~2.0–3.2 m/s, fast run/sprint ~4.5–6.6 m/s).
6. **Optional Channels & Finger / Twist Policies (WS04 / WS05)**:
   - **Authored finger tracks present**: Preserved intact (`Fist_Test`, `Guitar_Grip`, Mixamo full-hand FBXs). Never overwritten by procedural curl.
   - **Finger tracks absent on articulated hand rig**: Engine applies a context-appropriate **Neutral Hand Pose fallback** (`Relaxed`, `CombatFist`, `InstrumentReady`) driven from bind-pose geometry rather than leaving splayed T-pose robot fingers.
   - **Basic rig without fingers**: Fallback is skipped; no missing-bone errors, no fake joints injected.
   - **Authored twist tracks present** (e.g., embedded `Forearm_Twist_Test`): Procedural forearm twist solver detects the authored track and **yields** so no **double-twist** ever occurs.
   - **Twist tracks absent on clip** (e.g., external 24-bone FBX on a 54-bone rig): Procedural twist solver smoothly drives `ForeArmTwist` at `+0.5 × residual hand axial twist` when pronating/supinating.
   - **Additive Ankle Alignment Guard**: Limb alignment during retargeting stops at the ankle/shin (`Leg`) and inherits shin delta onto `Foot`/`ToeBase` so differences in bind ankle-toe slope never pitch boots up off the floor at idle.

---

## 6. Section E — Export Pipeline (Meshy -> Blender -> glTF / FBX)

### E.1 Blender Export Checklist for Characters (`.glb`)
1. **Armature Hygiene**:
   - Work in Meters (`Unit Scale = 1.0`).
   - Select Armature + Mesh -> `Ctrl+A -> Apply Scale` in **Rest Pose** (keep object scale `[1,1,1]`, verify mesh bbox `min.y ≈ 0.000`).
   - Remove IK targets, pole targets, WGT control shapes, and unused `*_End` tip bones, **or** enable **Export -> Animation / Armature -> `Only Deform Bones`** (with `Deform` unchecked on all non-deform control/helper bones).
   - Ensure consistent bone roll (`Roll`) along limb flexion axes so elbow `+Y`/`+Z` and knee sagittal axes do not flip asymmetrically left vs right.
2. **NLA / Baked Verification Clips**:
   - Bake any control-rig animations onto deform bones before clearing constraints (`Bake Action` -> `Visual Keying` + `Clear Constraints` + `Only Selected Deform Bones`), pushing each clean action onto its NLA track if embedded verification clips are desired.
3. **glTF 2.0 Exporter Settings (Blender)**:
   - Format: `glTF Binary (.glb)`.
   - Include: `Selected Objects` (only character meshes + deform armature) or clean scene.
   - Transform: `+Y Up` checked.
   - Data -> Mesh: `Apply Modifiers`, `UVs`, `Normals`, `Tangents` checked.
   - Data -> Material: `Export` (`PNG` textures embedded).
   - Data -> Armature: `Export Deformation Bones Only` (recommended).
   - Data -> Skinning: `Include` (`<= 4` bone influences per vertex, normalized).
   - Animation: `Bake All Objects Animations = Off` (export baked NLA strips cleanly without generating unwanted camera/world tracks), `Optimize Animation Size` careful not to drop key single-frame poses (`Keep` constant/stepped end keys).
4. **Source Preservation**:
   - Keep the editable `.blend` master file and original raw Meshy downloads in an external/studio project archive (never force raw `80+ MB` `.blend` source masters into the runtime distribution or standard code Git history).

### E.2 Animation-Only Clips (`.fbx` / Mixamo)
- Export in-place Mixamo `.fbx` without skin mesh (`Without Skin`) or matching canonical Mixamo skeleton hierarchy for project `Content/Animations/` retargeting.

---

## 7. Section F — Validation Pipeline

1. **Automated CLI Audit** (`engine-cli validate-rig <path-or-dir> [--profile auto|basic|standard|advanced|cinematic] [--json]`):
   - Uses the exact production glTF importer (`import_gltf_preserving_inverse_bind_matrices`).
   - Checks hierarchy cycles, missing core bones, duplicate names, ambiguous semantic mappings, non-finite transforms, IBM residual error, stature bounds, weight normalization, out-of-bounds joint indices, unweighted deform bones, finger coverage, twist presence, axial alignment, morph targets, and clip channel compatibility.
2. **Engine Unit & Regression Tests**:
   - `cargo test -p engine_animation` (retargeting, wrist/twist limits, optional channels, Foot IK stabilization, validator logic).
   - `cargo test -p engine_physics` (character controller ground snap without upward creep).
   - `cargo test -p engine_gameplay --test locomotion_refinement_suite` (multi-rig locomotion + startup knee/pelvis check + finger & twist verification).
   - `cargo run -p engine_cli --example a03_gpu` (real Vulkan **CPU vs GPU** LBS & DQS skinning parity, `0 NaN`).
3. **Visual & Runtime Verification (Editor, PIE, Standalone)**:
   - Inspect close-ups in T-pose / Rest Pose / Spawn (`Idle`), confirming:
     - **Zero bent knees at startup** (pelvis stable, no double-drop or idle capsule creep, boots flat on ground, `rootY` drift ≈ 0 over 2+ seconds).
     - **Fingers & hands** curl cleanly during `Fist_Test` / grip poses and rest naturally in `Idle` without collapsing vertices.
     - **Wrists & forearms** show smooth pronation/supination gradients in `Forearm_Twist_Test` and external locomotion without double-twist or candy-wrapper pinching.
     - **Sockets** attach equipped props cleanly at `RightHand` / `Spine2`.

---

## 8. Section G — Acceptance Checklist

### Mandatory (Blocking Errors if Failed)
- [ ] Single connected humanoid hierarchy rooted above/at `Hips` with zero cycles and zero duplicate bone names.
- [ ] All core humanoid joints present and uniquely mapped (`Hips`, spine/chest, neck/head, left/right arm, forearm, hand, upper leg, lower leg, foot).
- [ ] Finite transforms, positive scale, valid unit bind rotations, `IBM * GlobalBind` residual `< 0.005 m`.
- [ ] Vertex weights finite, sum `1.0 ± 0.005`, zero out-of-range joint indices.
- [ ] Feet resting at `Y ≈ 0.0 m` in bind pose; zero bent-knee / pelvis-drop drift across first 2 seconds of grounded `Idle`.
- [ ] Passes CPU and GPU skinning parity (`0 NaN`, no exploding vertices under LBS or DQS).
- [ ] Passes `engine-cli validate-rig --profile <target>` with `0` errors across standalone/editor/PIE.

### Recommended
- [ ] Root & Armature export scale = `[1.0, 1.0, 1.0]` and metric stature `1.65–1.95 m`.
- [ ] Maximum `4` bone influences per vertex (100% hardware GPU skinning compatible).
- [ ] 100% weighted deform joints (`0` unused deform joints in skin).
- [ ] Export `<= 25k` triangles, clean edge loops at knees/elbows/shoulders/fingers, normals + tangents included.
- [ ] Embed verification clips (`Idle`, `Walk`, `Run`, `Jump`, `Land`, `Relaxed_Pose`, `Fist_Test`, grip test, `Forearm_Twist_Test`).

### Optional Capabilities (Profile-Dependent)
- **Standard+**: Clavicles, toes, 5 articulated fingers × 3 phalanges per hand (weighted).
- **Advanced+**: Weighted distal forearm twist bones (`LeftForeArmTwist`, `RightForeArmTwist`) + interaction sockets.
- **Cinematic**: Facial joints (`Jaw`, `LeftEye`, `RightEye`, brow/lid/lip bones) and/or facial morph targets.

### Not Yet Supported (Planned Future Milestones)
- GPU compute shader path for >4 secondary weights (`JOINTS_1`/`WEIGHTS_1` runs on CPU fallback only; keep meshes at `<= 4` influences/vertex).
- Dedicated solver pipelines tailored exclusively to full-body Cinematic muscles, eyelid/pupil saccade IK, or proxy-constraint auto-driving inside glTF runtime import.
- Multi-bone serial twist chains (`Twist_01`, `Twist_02`, `Twist_03` per segment) — currently single distal forearm twist per arm is procedurally assisted when clip keys are absent.

### Known Limitations
- Legacy characters rigged on Mixamo 24-joint or 28-joint Basic skeletons remain supported through capability profiles (`Basic`), using wrist/arm clamping and whole-hand positioning without finger phalanx articulation.
- Authoring non-uniform scale or non-zero translation on child bones during animation causes shear in DQS/retargeting; only `Hips` should receive animated translation.
