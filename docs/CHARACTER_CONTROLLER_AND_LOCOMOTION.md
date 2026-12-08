# Advanced Character Controller & Locomotion System

## 1. Architecture & Single-Writer Transform Authority (`§1`, `§2`)

RedDragonEngine decouples character movement, physical collision, skeletal animation, procedural IK, ragdoll dynamics, and contextual interactions through an explicit single-writer authority contract (`MotionAuthorityMode`):

| Authority Mode | Transform Owner | Animation & Physics Behavior |
|---|---|---|
| `PhysicsDrivenInPlace` | Stateful Capsule Motor (`PhysicsWorld::move_character_capsule_stateful`) | Root `Hips` horizontal XZ (and airborne Y) locked in model space (`lock_root_bone_in_place`); zero fighting between clip root drift and physical trajectory. |
| `RootMotionFull` | Animation Root Motion (`extract_clip_root_motion`) | Full 3D root delta extracted loop-safely from clip keyframes and swept through the physical capsule collider. |
| `HybridRootHorizontalPhysicsVertical` | XZ: Animation Root Motion · Y: Ballistic Gravity & Rapier Sweep | Melee lunges and dodge bursts drive horizontal travel while vertical gravity, step-up, and slopes remain physically authoritative. |
| `MotionWarpedAction` | `MotionWarper` (`engine_animation::root_motion`) | Warps root translation and yaw smoothly onto dynamic world anchors (vaults, mantles, contextual seat entry). |
| `RagdollDriven` | 15-Node XPBD `ArticulatedRagdoll` (`engine_physics::ragdoll`) | Physical pelvis owns root world coordinates; transitions seamlessly into pose-matched `Supine` or `Prone` Get-Up without teleportation. |
| `VehicleSeated` | Vehicle Chassis + `ContextualVehicleController` | Vehicle chassis owns root transform while Two-Bone Hand IK and Foot IK bind hands and feet to the rotating 3D steering wheel and pedals. |

### Configurable Movement Profiles (`CharacterMovementProfile`)
Profiles are 100% data-driven and JSON-serializable (`crates/engine_gameplay/src/character_locomotion.rs`), supporting humanoids, bosses, agile scouts, tactical shooters, and non-humanoid quadruped creatures:
- **Presets**: `preset_humanoid_athletic`, `preset_heavy_brawler`, `preset_agile_parkour`, `preset_tactical_strafe`, `preset_quadruped_creature`.
- **Supported Domains (`MovementDomain`)**: `Grounded` (walk, run, sprint, acceleration/deceleration, pivot inertia, smooth turn-rate rotation, lock-on multidirectional strafing, slopes, stairs, moving platforms with linear + yaw carry), `Airborne`, `Crouching` (with `has_ceiling_clearance` uncrouch gate), `Sliding` (sprint -> crouch power-slide), `Dodging`, `Rolling`, `Climbing`, `ParkourTraversal` (`StepUp`, `Vault`, `Mantle`, `LedgeGrab`), and `Swimming` (buoyancy + 3D water locomotion).
- **Fixed-Timestep Substepping & Render Interpolation**: `UniversalCharacterMotor` integrates deterministic `120 Hz` fixed substeps and exposes `interpolated_position()` for jitter-free high-refresh rendering.

---

## 2. Root-Cause Jump, Fall & Landing Fixes (`§3`)

Three architectural defects causing floaty jumps, mid-ascent mesh drops, and ground clipping were identified and eliminated:
1. **Stateful Ground-Snap Gating (`crates/engine_physics/src/lib.rs`)**: `move_character_capsule_stateful` strictly disables `enable_snap_to_ground (0.20 m)` and `autostep` whenever `!was_grounded || desired_translation.y > 0.001`, eliminating the 24 cm mid-air downward snap after launch and supporting negative LiDAR street elevations (`y < 0`) without flat `y >= 0.0` clamping.
2. **Elimination of Per-Frame Blueprint Gravity Overwrite & Asymmetric Ballistic Gravity (`crates/engine_editor/src/app/character_rig.rs`, `pie_loop.rs`)**: `sync_character_blueprint_to_controller` is now change-detected via variable signature hashing, and airborne integration applies distinct `gravity_up_m_s2` (`22.0` + `short_hop_gravity_mult` when releasing Jump early), `gravity_apex_m_s2` (`16.5`), and `gravity_down_m_s2` (`30.5`) capped at `terminal_fall_speed_m_s`.
3. **Zero Mid-Ascent `Hips.y` Drop & Damped Sole Alignment (`survival_horror_anims.rs`, `root_motion.rs`, `pie_loop.rs`)**: Removed the sinusoidal `Hips.translation.y` arc from `Jump` that previously peaked at `0.36 s` and pulled the visual mesh downward while the capsule was still ascending, added 7 distinct phase clips (`JumpStart`, `Jump`, `JumpApex`, `Fall`, `LandLight`, `LandHeavy`, plus `FallDamage`), and damped `smoothed_foot_align_y` continuously across takeoff and touchdown.

---

## 3. Consolidated Animation Runtime & Compression (`§4`, `§10`)

- **Single Authoritative Graph (`UnifiedAnimGraph` in `crates/engine_animation/src/runtime_graph.rs`)**: Consolidates State Machine cross-fading (preserving `blend_from_time`), Sync-Grouped 1D/2D Locomotion Blend Trees (`SyncGroup` leader/follower phase matching), Layered & Additive Montages (`UpperBody`, `FullBody`, `Additive`), Float Curves (`AnimCurveRegistry`), loop-safe `AnimNotify` events, Root Motion / Root Lock, and Motion Warping — removing parallel/discarded animation evaluators.
- **`O(log K)` Binary-Search Sampling & Quantized Compression (`compression.rs`)**: `AnimationClip::sample_bone` uses `partition_point` binary search; `CompressedAnimationClip` combines error-bounded keyframe decimation with 48-bit Smallest-Three quaternions, 48-bit range-quantized translations, per-axis `u16` scale, and `u16` timestamps. The recorded `FastRun` run retained 5.91x heap compression with `< 0.25°` maximum angular error. Scale now uses 6 bytes per key (`[u16; 3]`), four bytes more than the earlier scalar-scale encoding; the older 6.90x report predates that format change.
- **Cross-Skeleton Namespace Normalization (`crates/engine_assets/src/lib.rs`)**: `normalize_bone_name` strips arbitrary `:` and `|` armature prefixes (`mixamorig5:Hips` -> `"hips"`, `Bip01_Pelvis` -> `"pelvis"`), enabling seamless retargeting across heterogeneous character rigs.
- **4-Tier Crowd Animation LOD & Update Rate Optimization (`lod_scheduler.rs`)**:
  - `Lod0Full60Hz` (`<= 14 m` or hero): 60 Hz full skeleton + full IK + LBS.
  - `Lod1Medium30Hz` (`14..30 m`): staggered 30 Hz evaluation with cached pose reuse.
  - `Lod2Reduced15Hz` (`30..68 m`): staggered 15 Hz evaluation restricted to core structural bones (`build_core_bone_lod_mask`, skipping 40+ finger/toe/face leaf bones).
  - `Lod3Culled` (`> 68 m` or off-frustum): 0 skeletal evaluations and 0 vertex skinning.
  - Adaptive sequential/parallel LBS (`apply_cpu_skinning_vertices` + `evaluate_and_skin_crowd_parallel`) eliminates Rayon thread-wake overhead on individual `< 1,024`-vertex sub-meshes while scaling across all CPU cores on large crowds.

---

## 4. Procedural IK, Two-Handed Equipment & Contextual Vehicles (`§5`, `§6`, `§8`)

- **Hierarchical Quaternion Two-Bone IK & Ground-Adaptive Foot IK (`procedural_ik.rs`)**:
  - `solve_two_bone_ik_chain` solves exact world-to-local joint rotations regardless of armature bone roll/axis convention, enforcing hinge angle limits and end-effector world orientation.
  - `FootPlacementIkSolver` probes terrain height and surface normals per foot (`probe_ground_surface`), lowers the pelvis smoothly on steps/slopes, tilts ankles to match ground normals, and locks stance-foot XZ coordinates to eliminate foot sliding on both 2-legged humanoids and 4-legged quadrupeds (`create_quadruped_creature_skeleton`).
  - `apply_aim_offset_and_look_at` distributes target tracking smoothly across `Spine`, `Spine1`, `Spine2`, `Neck`, and `Head`.
- **Generic Two-Handed Socket Attachments (`equipment_attach.rs`)**:
  - `SocketAttachmentSpec` (`items.json`) configures `grip_mode` (`OneHanded`, `TwoHanded`, `DualWield`, `PropCarry`), `off_hand_grip` (`SecondaryHandGripSpec`), `alternate_poses` (`Holstered`, `Rest`, `CombatReady`, `ActiveUse`, `Playing`), smooth Hermite transitions, and `held_collision` wall-deflection capsules.
  - Same-frame socket evaluation + `apply_hand_ik` locks the secondary hand (`LeftHand`) directly onto the held object's neck/foregrip (such as the Explorer electric guitar in *Metallari vs Truzzi*) with zero 1-frame lag.
- **Contextual Vehicle Entry, Door Articulation & Steering-Wheel / Pedal IK (`vehicle_interaction.rs`)**:
  - `ContextualVehicleController` drives an interruptible `ApproachingEntry -> OpeningDoor -> EnteringSeat -> SeatedDriving -> ExitingVehicle` lifecycle, articulating `door_front_left` via `set_world_vehicle_driver_door_open`, locking Left & Right Hands onto the 9-o'clock and 3-o'clock rim of the rotating 3D steering wheel (or handlebars), and placing Left & Right Feet onto brake/throttle pedals.

---

## 5. Combat Integration, Ragdoll & Pose-Matched Get-Up (`§7`)

- `ArticulatedRagdoll` (`crates/engine_physics/src/ragdoll.rs`) provides a 15-node XPBD solver supporting:
  - **Partial Limb Ragdoll & Physical Animation**: localized hit impulses deflect the struck arm/shoulder/torso physically via PD motor stiffness while legs remain grounded and controllable.
  - **Full Knockdown / Death Ragdoll & Pose-Matched Recovery**: full-body simulation with ground collision and Coulomb friction; `classify_resting_posture` inspects resting pelvis orientation (`Supine` vs `Prone`) and blends smoothly into `GetUpSupine` or `GetUpProne` at the exact resting root position and yaw without teleportation or floor clipping.

---

## 6. Visual 3D Character & Locomotion Debugger (`§9`)

- Accessible in the Editor via **`[F8]`**, **`Tools -> Sistemi Gameplay Specializzati -> Character, Locomotion & IK Debugger`**, or live MCP hook `engine-cli fire-hook locomotion.control --payload '{"op":"debugger","window":true,"overlay":true}'`.
- **3D Viewport Gizmo Layers**: Posed Skeleton & IK chains, Character Capsule & Slope/Wall Contact Normals, Foot IK Targets / Stance Locks / Knee Poles, Hand IK Grip Targets, Primary Socket RGB Triads & Swept Held-Object Colliders, Velocity / Braking-Stop / 90-Point Trajectory Trail, Ragdoll XPBD Links, and a floating World-Space State/Blend/Velocity HUD badge.
- **Interactive Inspector**: Live `CharacterMovementProfile` preset switcher & parameter sliders, Equipment Stance override tester, Animation Clip & Montage Previewer with timeline scrubbing, Ragdoll Partial/Knockdown test triggers, and live 4-Tier Crowd Animation LOD counters.

---

## 7. CLI Validation, Benchmarks & Asset Attribution (`§10`, `§11`)

- Run Release benchmarks. Crowd-size timing is summarized over 15 steady-state samples per size; the 600-frame stability section reports percentiles across its full run. Results depend on the machine and current asset availability, both of which are included in the JSON report:
  ```powershell
  cargo run --release -p engine_cli -- bench-locomotion --out docs/benchmarks/locomotion_after.json
  ```
- Run automated multi-skeleton, jump physics, two-handed grip IK, vehicle wheel IK, and ragdoll validation:
  ```powershell
  cargo run --release -p engine_cli -- validate-locomotion --out docs/benchmarks/locomotion_validation_report.json
  ```
- The generated `locomotion_validation_report.json` records a passing run. Vehicle hand IK is checked at a moderate `0.10 rad` wheel rotation with up to `5 cm` wrist-origin to palm-target error; lock-to-lock steering and a dedicated seated animation clip are not covered by this validator.
- Character/animation license provenance for *Metallari vs Truzzi* (Adobe Mixamo royalty-free license for `Remy.glb`, `Zombie.glb`, and companion clips; first-party procedural synthesis for engine clips; ODbL OpenStreetMap geodata) is documented in `projects/MetallariVsTruzzi/Content/Data/ATTRIBUTION.txt`.
