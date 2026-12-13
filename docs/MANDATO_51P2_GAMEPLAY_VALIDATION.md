# MANDATO 51-P2 — VALIDAZIONE GAMEPLAY 35-STEP, DRAGON EDITOR / PIE & REGRESSION SUITE (`WS82`–`WS85`)

## 1. Scenario Completo di Gameplay a Palermo (`WS82` — 35 Step Reali su Vulkan 1080p)

L'intero scenario end-to-end da **35 step** è stato eseguito in tempo reale sul binario standalone `MetallariVsTruzzi.exe` (`1080p`, `380` frame Vulkan reali registrati in `D:\rde-m51p2-evidence\videos\14_ws82_full_35_step_gameplay.mp4`):

1. **Esplorazione & Locomozione (Step 1–7)**: avvio in Piazza Noce (Palermo), camminata, corsa, sprint (`Shift`), salto (`Space`), salita sui marciapiedi con Foot IK su Rapier3D e movimento laterale (`Strafe`).
2. **NPC & Dialoghi (Step 8–9)**: interazione con NPC tramite `[E]` e apertura del dialogo con `portrait_salvo_dialogue.png`.
3. **Ciclo Fisico Chitarra Explorer (Step 10–14, 29–31)**: rilascio fisico nel mondo (`[X]` con rigid body attivo), avvicinamento con prompt contestuale, raccolta fisica (`[E]`), riposizionamento sulla schiena (`Spine2`), estrazione animata (`[R]` con handoff event al 42% su `RightHand`) e riposizionamento sulla schiena.
4. **Combattimento Disarmato, Armato & Abilità Speciali (Step 15–28)**: aggancio bersaglio (`[Tab]`), combo di pugni (`Attack`), combo di calci (`[C]`), combo armata con Two-Hand `LeftHand` IK sulla Chitarra Explorer, **Heavy Punch**, **Guitar Strike**, **Guitar Shockwave** e **Scream of the Damned**, ricezione danno (`DamageTest`), schivata (`[Z]`), knockback e sconfitta nemici; esecuzione musicale 60 FPS con `[G]`.
5. **Persistenza Atomica (Step 32–35)**: salvataggio rapido (`[F5]`) e ricaricamento (`[F9]`) con verifica integrità stato arma (`Holstered`/`Equipped`/`World`), inventario e posizione di Salvo senza duplicazioni né sparizioni.

---

## 2. Validazione Dragon Editor, Character Studio `[F8]`, UI Designer & PIE (`WS83`, `WS84`)

- **Dragon Editor (`engine-editor.exe --project MetallariVsTruzzi.eproj.json`)**: eseguito con bridge MCP live (`WS83`–`WS84`), catturando screenshot reali in:
  - Viewport Level su Piazza Noce con `Salvo_Ironclad` selezionato;
  - **Dragon Character Studio (`[F8]`)** con overlay scheletrico 3D e heatmap skin weights;
  - **Dragon UI Designer** su `WBP_MetallariActionHUD` con il nuovo ritratto `portrait_salvo_neutral.png`;
  - **Play-In-Editor (PIE)** attivo con HUD Metal Anime e combattimento live;
  - Salvataggio progetto (`engine.project_save`) e **riapertura pulita** in una nuova istanza di Dragon Editor con parità esatta di `entity_count` e asset (`D:\rde-m51p2-evidence\editor\ws83_ws84_editor_pie_report.json`).
- **Parità Editor / PIE / Standalone (`WS84`)**: tutti e tre gli ambienti condividono esattamente gli stessi asset (`Salvo_Ironclad.glb`, mappe `salvo_*_p2.png`, `player_clips.json` a 94 clip, `explorer_guitar.weapon.json`, `portrait_salvo_*.png` e `WBP_MetallariActionHUD.ui.json`).

---

## 3. Suite Completa di Regressione & Doc-Test (`WS85`)

Esecuzione integrale con `$env:CARGO_TARGET_DIR = 'D:\rde-m42-target'` — **541 test passati, 0 falliti**:

| Crate / Binario | Passati | Falliti | Note |
|---|---|---|---|
| `engine_animation` (`--lib`) | **29** | 0 | Include `tpose_to_apose_world_space_retargeting_aligns_arms_wrists_and_scaled_armature` & `spring_secondary_motion` |
| `engine_assets` (`--lib`) | **70** | 0 | Include `test_shared_engine_mixamo_library_imports_and_retargets` (`39/39` FBX v7700) |
| `engine_gameplay` (`--lib`) | **163** | 0 | Include `weapon_lifecycle_world_pickup_draw_play_sheathe_drop_roundtrip` |
| `engine_physics` (`--lib`) | **57** | 0 | Include capsule controller, raycast Foot IK & rigid body weapon lifecycle |
| `engine_render` (`--lib`) | **159** | 0 | `31` ignored (shader/GPU headless) |
| `engine_editor` (`--bins`) | **46** | 0 | Include `character_validator_and_zero_code_authoring_pass_on_real_and_authored_projects` |
| `engine_runtime` (`--bins`) | **17** | 0 | `4` `engine-runtime` + `13` `dragonfx_demo` |
| Doc-tests (`--doc` 5 crate) | **0** | 0 | Compilazione pulita |
| **TOTALE WORKSPACE M51-P2** | **541** | **0** | **100% GREEN** |
