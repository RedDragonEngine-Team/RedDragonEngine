# MANDATO 51-P — Animation & Retargeting Report

## Correzione strutturale dell'importer canonico glTF (`crates/engine_assets/src/lib.rs`)
Durante il primo test Vulkan, il retargeting di `Idle` da `Remy.glb` (Armature `+90° X`, T-pose) allo scheletro Meshy (Armature `0°` Y-up, A-pose) ruotava il protagonista di 90° sulla schiena e distorceva gli arti.
- **Fix applicato in `import_gltf_animations_for_skeleton`**: implementato il retargeting rotazionale in spazio globale coniugato sui rest-frame dei genitori (`dst_parent_global_rot^-1 * world_delta * dst_parent_global_rot * dst_bind.rotation`) + scalatura proporzionale del delta traslazione root (`Hips`).
- **Verifica regressioni**: 69/69 test di `engine_assets` superati (inclusi `test_remy_glb_skeleton_and_animations` e `test_zombie_glb_and_animations`).

## Clip attive sul nuovo scheletro (14 clip caricate)
- **Native GLB Meshy**: `Walk` (`Walking`, 1,03 s), `Run` (`Running`, 0,63 s) — verificate in `shots/13_walk_pose.png` e `shots/13b_run_pose.png` (zero deformazioni).
- **Retargettate FBX (`Content/Data/player_clips.json` -> `import_binary_fbx_animation`)**:
  - `Idle`: `Salvo/idle_alert.fbx` (20 tracce, 9,97 s) — verificata in `shots/01_front.png`, `02_rear.png`, `10b_concert.png` (posa combattente naturale, zero deformazioni sulle spalle).
  - `Jump`: `Mixamo/Jumping.fbx` (22 tracce, 2,37 s).
  - `Dodge`: `Mixamo/05_01_017_dodge_B.fbx` (23 tracce, 9,83 s).
  - `GuitarPlaying`: `Mixamo/Guitar_Playing.fbx` (22 tracce, 4,77 s).
  - `Death`: `Mixamo/Standing_React_Death_Backward.fbx` (22 tracce, 3,62 s).
  - `anim.combat.light_1`: `Mixamo/05_04_007_attack_02.fbx` (23 tracce, 5,23 s).
  - `anim.combat.heavy_punch`: `Mixamo/05_04_008_attack_03.fbx` (23 tracce, 5,63 s).
  - `anim.combat.guitar_sweep`: `Mixamo/Standing_Melee_Attack_Horizontal.fbx` (22 tracce, 2,40 s) — verificata in `shots/12_guitar_hand.png`.
  - `anim.combat.growl_roar` & `anim.combat.ultimate_scream`: `Mixamo/05_02_012_fight chest pound.fbx` (23 tracce, 5,63 s).
