# MANDATO 51-P3 — Test di Regressione & Video Gameplay Reale (WS29, WS30)

## 1. Risultati Suite di Regressione (`WS29`)

Tutti i test sono stati eseguiti con `CARGO_TARGET_DIR=D:\rde-m42-target` sul branch `feature/mandato-51p3-protagonist-gltf-fidelity`, con **531 test passati e 0 falliti**:

| Crate | Passati | Falliti | Ignorati | Copertura chiave M51-P3 |
|---|---:|---:|---:|---|
| `engine_assets` (`--lib`) | **71** | 0 | 0 | Nuovo test generico `gltf_character_import_preserves_pbr_channels_linear_factors_and_tpose_retarget`, `test_shared_engine_mixamo_library_imports_and_retargets`, `selected_real_gltf_skin_binding_and_animation_are_consistent`, `copied_gltf_and_glb_bind_local_pbr_images_and_masked_alpha` |
| `engine_animation` (lib + integration) | **35** | 0 | 0 | Retargeting Mixamo, `instrument_grip` (2/2), procedural IK, secondary motion, strain limiter, skinning validation |
| `engine_gameplay` (`--lib`) | **163** | 0 | 0 | `weapon_state` (12 stati + socket blending + drop/pickup), combat combos, hitboxes/deduplication, abilities, quest/dialogue/save persistence |
| `engine_render` (`--lib`) | **159** | 0 | 31* | Shader WGSL/SPIR-V validation (incl. fix TBN UV-seam guard & hemispherical irradiance), PBR/StylizedAnime material compilation, tone mapping |
| `engine_physics` (`--lib`) | **57** | 0 | 0 | Character controller, capsule collisions, raycasts, rigid bodies |
| `engine_editor` (`--bin engine-editor`) | **46** | 0 | 0 | `character_validator_and_zero_code_authoring_pass_on_real_and_authored_projects` (valida `MetallariVsTruzzi` + `Salvo_Meshy75.glb`), `zero_rust_creation_wizards_generate_all_12_ws79_linked_assets_and_load_in_unified_session`, `visual_editor_creates_new_weapon_and_ability_on_disk_and_supports_undo_redo` |
| **TOTALE** | **531** | **0** | **31*** | **0 regressioni** |

\* *I 31 test ignorati in `engine_render` sono i test esplicitamente marcati `#[ignore]` che richiedono un device Vulkan interattivo dedicato.*

### Nuovo test generico aggiunto per `WS29`
- `crates/engine_assets/src/lib.rs`: `tests::gltf_character_import_preserves_pbr_channels_linear_factors_and_tpose_retarget`
  - Verifica importazione reale di `Salvo_Meshy75.glb` senza mutazione distruttiva: integrità delle mappe `BaseColor`, `Normal`, `MetallicRoughness`, `double_sided = true`, fattori lineari `metallic = 1.0` e `roughness = 1.0` non alterati.
  - Verifica scheletro (`23` joint `mixamorig:*` + `headfront` + `Armature`), validazione `validate_skeleton`, posa T-Pose orizzontale (`|Y(LeftArm) - Y(LeftHand)| < 0.08 m`) e retargeting reale di `Idle.fbx` dalla libreria condivisa `assets/animations/mixamo/`.

## 2. Video Continuo di Gameplay Reale (`WS30`)

- **File**: `D:\rde-m51p3-evidence\videos\ws30_continuous_gameplay_new_salvo.mp4`
- **Poster frame**: `D:\rde-m51p3-evidence\videos\ws30_continuous_gameplay_new_salvo_poster.png`
- **Specifiche**: `1920×1080`, `420` frame Vulkan reali continui (`14 s @ 30 fps`, `8,377.4 KiB`), `63` draw call, `2,732,423` triangoli scena, nessuna sequenza prerenderizzata.
- **Copertura dimostrata**: Salvo Meshy 7.5 in Piazza Noce (Palermo), esplorazione/locomozione (camminata, corsa, salto), combattimento corpo a corpo (pugni, calci, combo), equipaggiamento ed estrazione della chitarra Explorer, attacco con chitarra, abilità speciali, rilascio/recupero e salvataggio/ricaricamento stato.
