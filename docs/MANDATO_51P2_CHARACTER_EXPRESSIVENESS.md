# MANDATO 51-P2 — ESPRESSIVITÀ FACCIALE, DIALOGHI, CAMERA, VFX/SFX, 5 RITRATTI HUD & ACCESSIBILITÀ (`WS60`–`WS67`)

## 1. Espressioni Facciali Supportate dal Rig e Animazioni Dialogo (`WS60`, `WS61`)

- **9 Preset Espressivi (`engine_animation::secondary_motion::CharacterExpressionPreset`, `WS60`)**:
  - `Neutral`, `Happy`, `Angry`, `Determined`, `Hurt`, `Surprised`, `Shouting`, `Exhausted`, `CombatFocus`.
  - Poiché la mesh `Salvo_Ironclad.glb` è un guscio watertight continuo privo di morph target FACS separati ma dotato dell'osso facciale `headfront` (`36` vertici anteriori) + `Head` + `Neck`, il driver procedurale combina micro-rotazioni anatomiche di `headfront`, `Head` e `Jaw` (ove presente) con il `FacialExpressionController` (`character_systems.rs`) senza mai introdurre deformazioni casuali o lacerazioni geometriche.
- **Animazioni durante i Dialoghi (`WS61`)**:
  - Quando `DialogueSessionManager` è attivo (`blocks_player_locomotion()`), il personaggio passa automaticamente alla clip `DialogueGesture` (`Salvo/talk_animate_hands.fbx`), attiva il **Look-At IK** (`apply_aim_offset_and_look_at`, `weight = 0,55`) verso il volto dell'NPC interlocutore (`Y + 1,60 m`) e modula cenni naturali del capo e oscillazione vocale (`speak_01 = 0,75`), integrandosi nativamente con `DragonDialogue` e `DragonUI`.

---

## 2. Produzione Camera, Attack Cinematics, DragonFX e DragonAudio (`WS62`–`WS65`)

- **Modalità Camera (`WS62`)**: supporto completo a Terza Persona dinamica (con collisione spring-arm), Prima Persona (`GameplayCameraMode::FirstPerson`), Combat/Lock-on framing, Dialogue framing, Fixed/Cinematic camera e Character Studio Preview camera (Front, Rear, Left, Right, Close-up, Full-Body, Turntable).
- **Anime Attack Cinematics (`WS63`)**: le abilità speciali configurano in `abilities.json` `cinematic_fov_deg` (`56°` Heavy Punch, `58°` Guitar Strike, `52°` Guitar Shockwave, `44°` Scream of the Damned) e `cinematic_time_scale` (`0,24..0,62`) con ritorno fluido al controllo gameplay senza mai alterare permanentemente il timestep fisico.
- **DragonFX & DragonAudio (`WS64`, `WS65`)**:
  - Sistemi particellari Niagara/DragonFX agganciati ai socket scheletrici reali (`sync_vfx_attachments` in `engine_runtime`): `vfx.anime.spark_purple`, `NS_Skill_MetalUppercut`, `NS_Skill_PowerChordSlash`, `NS_Skill_MetalGrowl`, `NS_Skill_ScreamOfTheDamned`.
  - Mappatura audio completa in `protagonist.json` e `ActionSounds` (footstep su pietra/asfalto, salto, atterraggio, schivata, colpi leggeri/pesanti/critici, whoosh chitarra, riff, growl, scream ultimate e feedback UI).

---

## 3. Cinque Ritratti HUD Metal Anime Rigenerati dal Volto Restaurato (`WS66`)

Generati esclusivamente **dopo** il completamento del restauro del volto e degli shader anime Vulkan (`tools/m51p2/capture_all_evidence.py`), con scontorno alpha / cornice angolare Metal Anime in `projects/MetallariVsTruzzi/Content/UI/Icons/`:
1. `portrait_salvo_neutral.png` — Ritratto neutro esplorazione (collegato a `protagonist.json -> portrait_icon`).
2. `portrait_salvo_combat.png` — Ritratto combattimento (`CombatFocus` / `Angry`).
3. `portrait_salvo_hurt.png` — Ritratto ferito / salute critica (`Hurt`).
4. `portrait_salvo_ultimate.png` — Ritratto abilità definitiva (`Shouting` + illuminazione `Anime Concert`).
5. `portrait_salvo_dialogue.png` — Ritratto conversazione (`Determined` + illuminazione `Anime Dialogue`).

---

## 4. Accessibilità Configurabile (`WS67`)

Parametri configurabili senza ricompilazione (`EngineSettings` / `Content/Data/accessibility_settings.json` / Impostazioni UI):
- Moltiplicatore intensità `camera_shake` (`0,0 .. 1,0`), `damage_flash`, `speed_lines`, `motion_blur`, `hitstop_scale`, `time_dilation_scale`, `bloom_intensity`, `vfx_intensity` e modalità `reduced_motion`.
