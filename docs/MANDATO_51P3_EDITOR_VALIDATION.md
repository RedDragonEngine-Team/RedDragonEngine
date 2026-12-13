# MANDATO 51-P3 — Dragon Editor, Character Import Wizard & Original Material Mode (WS25–WS27)

## 1. Character Import Wizard & Variant Selection (`WS25`)

Esteso il pannello canonico `Character Studio / Rig & Animation Debugger` in `crates/engine_editor/src/character_debug.rs` senza creare alcun editor parallelo:
- **Selettore varianti personaggio (`protagonist.json -> character_variants`)**: consente di commutare con un clic tra `salvo_meshy75` (`Content/Characters/Salvo_M75/Salvo_Meshy75.glb`), `salvo_ironclad_51p2` (`Content/Characters/Salvo/Salvo_Ironclad.glb`) e `remy_fallback` (`assets/characters/remy/Remy.glb`), aggiornando `protagonist.json` in modo non distruttivo e preservando statistiche, inventario, missioni e salvataggi.
- **Rilevamento automatico scheletro & T-Pose**: mostra numero ossa, template (`Mixamo`), altezza reale, clip native incorporate e compatibilità con la libreria condivisa `assets/animations/mixamo/` (39 FBX).
- **Character Validator (`validate_project_character_headless`)**: verifica in-process modello, scheletro, clip native/retargettate, socket arma (`Spine2`, `RightHand`, `LeftHand`), collider e persistenza su disco.

## 2. Original Material Mode (`WS26`)

Introdotto sia nel runtime (`crates/engine_runtime/src/main.rs`) sia nel Dragon Editor (`crates/engine_editor/src/app/character_rig.rs` + `crates/engine_editor/src/character_debug.rs`):
- Per ogni materiale glTF importato viene registrata automaticamente anche la versione non alterata `gltf_orig_<nome>` con `ShadingModel::DefaultLit` e texture embedded originali.
- In Dragon Editor è disponibile il selettore immediato di confronto tra:
  - **Original glTF PBR** (`gltf_orig_*`, zero alterazioni su texture o shader)
  - **Engine PBR** (`DefaultLit` con pipeline completa)
  - **StylizedAnime** (cel-ramp, rim light, outline selettivo preservando le texture 8K/4K originali)
  - **Custom Material Asset** (override opzionale da `.mat.json`)
- La funzionalità è completamente generica e valida per qualsiasi asset glTF/GLB importato nell'engine, non specifica di Salvo.

## 3. Parità Dragon Editor, PIE e Standalone (`WS27`)

- **Build Release aggiornata**: `D:\rde-m42-target\release\engine-editor.exe` e `D:\rde-m42-target\release\engine-runtime.exe` compilati con `0` errori.
- **Standalone sincronizzata**: `D:\rde-m51-evidence\STANDALONE\MetallariVsTruzzi` allineata con `Salvo_Meshy75.glb`, `protagonist.json`, `explorer_guitar.weapon.json` (ricalibrato T-Pose) e i 5 nuovi ritratti HUD 8K (`portrait_salvo_*.png`).
- **Validazione automatica Editor**: `engine_editor::character_debug::locomotion_bridge_tests::character_validator_and_zero_code_authoring_pass_on_real_and_authored_projects` **PASSATO** (`46/46` test `engine_editor` verdi), confermando che l'editor carica `Content/Characters/Salvo_M75/Salvo_Meshy75.glb` (e non Remy) come protagonista di `MetallariVsTruzzi`.
- **Cattura live & log**: `D:\rde-m51p3-evidence\editor\ws27_dragon_editor_live_salvo_m75.png` e `D:\rde-m51p3-evidence\editor\dragon_editor_live_stdout.log`.
