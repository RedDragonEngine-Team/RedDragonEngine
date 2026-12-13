# MANDATO 51-P2 — FEATURE MATURITY MATRIX (`WS90`)

Classificazione rigorosa di tutte le funzionalità realizzate, estese e validate durante il Mandato 51-P2 secondo i quattro livelli prescritti dal mandato:
- **`Prototype`**: dimostrazione tecnica iniziale con copertura parziale.
- **`Functional`**: implementazione generica funzionante e coperta da test unitari.
- **`Validated in MetallariVsTruzzi`**: integrata e verificata visivamente/funzionalmente nel videogioco reale su Vulkan 1080p.
- **`Production Ready`**: generica, data-driven, documentata, coperta da test di regressione, ispezionabile in Dragon Editor e validata senza regressioni prestazionali su RTX 3060.

---

## Matrice di Maturità per Sottosistema (`WS00`–`WS85`)

| Workstream | Funzionalità / Sottosistema | Crate / Modulo | Livello di Maturità | Evidenza / Test |
|---|---|---|---|---|
| `WS00`–`WS04` | Audit geometrico, scheletrico, UV e texture 4K non distruttivo | `tools/m51p2/`, `engine_assets` | **Production Ready** | `character_audit_metrics.json`, SHA-256 bit-exact |
| `WS06`–`WS11` | Face Texture Restoration, 14-Region Semantic Map & PBR De-Plasticizing | `tools/m51p2/character_texture_pipeline.py` | **Validated in MetallariVsTruzzi** | `salvo_{basecolor,normal,mr}_p2.png`, `01..06_*.png` |
| `WS12`–`WS16` | Multi-Domain StylizedAnime Shader (Skin SSS, Face, Cornea Eye, Dual-Band Hair, Leather/Cloth/Metal) | `engine_render::shaders` (`shading_model == 4u`) | **Production Ready** | `10..16_*.png`, 62 draw call invariati |
| `WS17` | Temporal-Stable Geometric-Normal Anime Silhouette Outline (`ndv_geom`) | `engine_render::shaders` | **Production Ready** | Zero doppio bordo / zero shimmering su capelli e volto |
| `WS18`–`WS20` | Character Nocturnal Fill & 11 Preset Artistici Anime (`AnimeIndoor` incluso) | `engine_render::lighting_presets` | **Production Ready** | `shots/presets_ws20/preset_01..11.png` (`70–80 FPS`) |
| `WS21`–`WS22` | Skeleton Validator & Upper-Chest Shoulder Weight Leakage Repair | `engine_animation::skinning` | **Production Ready** | `validate_skeleton`, `repair_humanoid_torso_shoulder_weights` |
| `WS23` | GPU Skeletal Skinning + CPU Dual Quaternion Skinning (DQS) | `engine_render`, `engine_animation::skinning` | **Production Ready** | `1–100` NPC stress test su RTX 3060 (`67–105 FPS`) |
| `WS24` | World-Space Limb-Aligned Retargeting (T-Pose ↔ A-Pose + Scaled Armature) + 39-Clip Shared Mixamo Library | `engine_animation::retarget`, `engine_assets::fbx_binary_anim` | **Production Ready** | `tpose_to_apose_world_space_retargeting_*`, `39/39` FBX v7700 |
| `WS25` | Finger Rig (assente sulla mesh chiusa; presa risolta via Socket + Two-Hand IK) | `engine_animation::procedural_ik` | **Validated in MetallariVsTruzzi** | Documentato in `MANDATO_51P2_LIMITATIONS_AND_NEXT_STEPS.md` |
| `WS26`, `WS60` | Espressività Facciale Non Distruttiva (`headfront` + `Head`/`Neck`, 9 preset + modulazione dialogo) | `engine_animation::secondary_motion` | **Validated in MetallariVsTruzzi** | `07..09_expression_*.png`, video `02_facial_expressions` |
| `WS27` | Sub-Stepped Spring-Bone Secondary Motion (capelli, tracolla, accessori + collisione corpo + LOD) | `engine_animation::secondary_motion` | **Production Ready** | `spring_secondary_motion_is_bounded_*` |
| `WS28`, `WS68`–`WS74` | Dragon Character Studio (`[F8]`: Overview, Heatmap, Materiali, Armi/Combo/Libreria Mixamo, Validatore) | `engine_editor::character_debug` | **Production Ready** | `ws74_character_validation_report.json` (`0` errori, `0` warning) |
| `WS29`–`WS36` | Locomozione Direzionale a 94 Clip, Rapier Foot IK, Look-At IK, Upper/Lower Body & Animation Events | `engine_animation`, `engine_runtime` | **Validated in MetallariVsTruzzi** | Video `03_complete_locomotion.mp4`, `04_foot_ik_curbs.mp4` |
| `WS38`–`WS45` | Melee Combat Data-Driven (Pugni, Calci, Combo ramificate, Hitbox Swept/Dedup, Reazioni direzionali, Parata/Schivata, Hitstop) | `engine_gameplay`, `Content/Data/combos/` | **Validated in MetallariVsTruzzi** | `22_punch_impact.png`, `23_kick_impact.png`, video `05..06` |
| `WS46`–`WS58` | Generic 12-State Weapon State Machine (Pickup fisico, Draw/Sheathe animati, Two-Hand IK, Suonare 60fps, Drop fisico, F5/F9 Save/Load) | `engine_gameplay::weapon_state`, `m50_unified_session` | **Production Ready** | `17..21_guitar_*.png`, `31..32_guitar_playing_*.png`, video `07..10` |
| `WS53`, `WS63`–`WS65` | Abilità Speciali Metal Anime (*Heavy Punch*, *Guitar Strike*, *Guitar Shockwave*, *Scream of the Damned*) + Camera/FX/Audio | `engine_gameplay`, `engine_runtime`, `abilities.json` | **Validated in MetallariVsTruzzi** | `24..26_*.png`, video `11..13` |
| `WS59`, `WS75` | Zero-Code Character, Weapon & Combo Authoring (`stage_mic_stand.weapon.json` + test challenge) | `engine_editor::character_debug`, `weapon_state` | **Production Ready** | `ws75_zerocode_challenge_report.json` |
| `WS66` | 5 Ritratti HUD Metal Anime RGBA 512×512 generati dal volto Vulkan restaurato | `Content/UI/Icons/portrait_salvo_*.png` | **Validated in MetallariVsTruzzi** | `30_hud_new_portrait.png` |
| `WS76`–`WS81` | GPU Skinning, Animation LOD Budget Manager & Benchmark 1–100 NPC su RTX 3060 | `engine_animation::lod_scheduler`, `engine_runtime` | **Production Ready** | `rtx3060_npc_stress_benchmark.json` |
| `WS82`–`WS85` | Scenario Gameplay 35 Step, Parità Dragon Editor / PIE / Standalone & Regression Suite | `engine_runtime`, `engine_editor` | **Validated in MetallariVsTruzzi** | Video `14_ws82_full_35_step_gameplay.mp4` |
