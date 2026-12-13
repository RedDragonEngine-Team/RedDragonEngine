# MANDATO 51-P2 — LIBRERIA CONDIVISA ANIMAZIONI MIXAMO DELL'ENGINE (`39 Clip FBX v7700 60 FPS`)

## 1. Architettura Riutilizzabile Multi-Gioco

Su indicazione diretta dell'utente, le **39 animazioni Mixamo Binary FBX v7700 a 60 FPS** provenienti da `D:\materiale-per-engine\Animazioni metallari vs truzzi` sono state integrate nella libreria condivisa canonica di **RedDragonEngine** (senza modificare i file originali su `D:\`):

- **Directory libreria condivisa**: `assets/animations/mixamo/` (39 file `.fbx` + catalogo strutturato `assets/animations/mixamo/library_catalog.json`).
- **Prefisso virtuale multi-progetto (`engine_assets::player_clips`)**:
  - `ENGINE_MIXAMO_PREFIX = "EngineMixamo"` permette a qualsiasi videogioco basato su RedDragonEngine di referenziare una clip condivisa tramite `"EngineMixamo/<NomeFile>.fbx"` in `Content/Data/player_clips.json`, senza duplicare manualmente i binari FBX in ogni repository di gioco.
  - `list_engine_mixamo_library()` espone l'intero catalogo a **Dragon Character Studio (`[F8]` → Tab 3)** e agli strumenti di validazione (`WS74`).
  - `engine_editor::packager` risolve `EngineMixamo/...` durante l'esportazione standalone, garantendo parità completa tra Dragon Editor, PIE e pacchetto Standalone (`WS84`).

---

## 2. Validazione Tecnica Automatica (`39 / 39` Clip)

Il test automatico `fbx_binary_anim::tests::test_shared_engine_mixamo_library_imports_and_retargets` importa ogni singolo file FBX v7700 a 65 ossa e lo retargetta sullo scheletro reale a 24 ossa di `Salvo_Ironclad.glb` tramite il solver world-space T-pose → A-pose (`retarget_clip`):

- **Versione FBX**: `7700` su `39/39` file (`60 FPS`).
- **Ossa sorgente**: `65` joint Mixamo (`52` tracce animate incluse le dita).
- **Tracce retargettate su Salvo (24 ossa)**: **`22 / 22`** joint corporei attivi su tutte le 39 clip (`Hips`, `Spine..Head`, `Left/RightShoulder..Hand`, `Left/RightUpLeg..ToeBase`).
- **Report JSON completo**: `D:\rde-m51p2-evidence\audit\engine_mixamo_39_library_audit.json`.

---

## 3. Catalogo Completo delle 39 Animazioni Condivise

| # | File FBX (`EngineMixamo/...`) | Categoria | Durata (s) | Loop | Tag Suggerito / Integrazione |
|---|---|---|---|---|---|
| 1 | `Arm Stretching.fbx` | Idle & Ambient | 8,87 | No | `anim.idle.arm_stretching` / `IdleRelaxed` |
| 2 | `Boxing.fbx` | Melee — Punches | 1,73 | No | `anim.combat.boxing` / `PunchBoxingFlurry` |
| 3 | `Cartwheel.fbx` | Jump, Dodge & Acrobatics | 3,53 | No | `anim.acro.cartwheel` / `DodgeCartwheel` |
| 4 | `Center Block.fbx` | Defense & Guard | 1,77 | Sì | `anim.defense.center_block` / `BlockCenter` |
| 5 | `Change Direction.fbx` | Locomotion & Traversal | 2,15 | No | `anim.loco.change_direction` / `PivotRun180` |
| 6 | `Climbing.fbx` | Locomotion & Traversal | 3,83 | Sì | `anim.loco.climbing` |
| 7 | `Double Leg Takedown - Attacker.fbx` | Melee — Kicks & Grapples | 7,22 | No | `anim.combat.double_leg_takedown_attacker` |
| 8 | `Dying.fbx` | Hit Reactions & Death | 4,65 | No | `anim.react.dying` / `Death` |
| 9 | `Entry.fbx` | Interaction & Emotes | 10,35 | No | `anim.action.entry` / `StageEntry` |
| 10 | `Flying Kick.fbx` | Melee — Kicks & Grapples | 2,00 | No | `anim.combat.flying_kick` / `KickFlying` |
| 11 | `Forward Jump.fbx` | Jump, Dodge & Acrobatics | 2,13 | No | `anim.loco.forward_jump` / `JumpForward` |
| 12 | `Front Twist Flip.fbx` | Jump, Dodge & Acrobatics | 2,17 | No | `anim.acro.front_twist_flip` |
| 13 | `Guitar Playing (1).fbx` | Guitar & Music | 3,97 | Sì | `anim.guitar.playing_solo` / `GuitarPlayingSolo` |
| 14 | `Guitar Playing.fbx` | Guitar & Music | 5,03 | Sì | `anim.guitar.playing` / `GuitarPlaying` |
| 15 | `Header Soccerball.fbx` | Interaction & Emotes | 1,93 | No | `anim.action.header` |
| 16 | `Hit On Side Of Body.fbx` | Hit Reactions & Death | 2,13 | No | `anim.react.hit_side_body` / `HitLeft`, `HitRight` |
| 17 | `Hit On The Back.fbx` | Hit Reactions & Death | 2,03 | No | `anim.react.hit_back` / `HitBack` |
| 18 | `Hit Reaction.fbx` | Hit Reactions & Death | 1,93 | No | `anim.react.hit_front` / `HitFront` |
| 19 | `Hook.fbx` | Melee — Punches | 1,90 | No | `anim.combat.hook` / `PunchHookLeft` |
| 20 | `Idle.fbx` | Idle & Ambient | 4,00 | Sì | `anim.idle.default` / `Idle` |
| 21 | `Illegal Knee.fbx` | Melee — Kicks & Grapples | 2,03 | No | `anim.combat.illegal_knee` / `KickKnee` |
| 22 | `Jump Attack.fbx` | Weapon & Guitar Combat | 2,53 | No | `anim.weapon.jump_attack` / `GuitarJumpAttack` |
| 23 | `Jump.fbx` | Jump, Dodge & Acrobatics | 1,37 | No | `anim.loco.jump` / `Jump` |
| 24 | `Jumping Down.fbx` | Jump, Dodge & Acrobatics | 2,33 | No | `anim.loco.jumping_down` / `HardLanding` |
| 25 | `Jumping Rope.fbx` | Idle & Ambient | 1,63 | Sì | `anim.idle.jumping_rope` |
| 26 | `Lead Jab.fbx` | Melee — Punches | 1,33 | No | `anim.combat.lead_jab` / `PunchJabLeft` |
| 27 | `Looking Around.fbx` | Idle & Ambient | 6,33 | Sì | `anim.idle.looking_around` / `IdleAlert` |
| 28 | `Martelo 2.fbx` | Melee — Kicks & Grapples | 2,10 | No | `anim.combat.martelo_kick` / `KickRoundhouse` |
| 29 | `Mma Kick.fbx` | Melee — Kicks & Grapples | 1,50 | No | `anim.combat.mma_kick` / `KickSide` |
| 30 | `Pushing.fbx` | Interaction & Emotes | 2,37 | Sì | `anim.action.pushing` |
| 31 | `Quad Punch.fbx` | Melee — Punches | 2,40 | No | `anim.combat.quad_punch` / `PunchComboFinisher` |
| 32 | `Reaction.fbx` | Hit Reactions & Death | 2,10 | No | `anim.react.heavy_stagger` / `Stagger` |
| 33 | `Right Hook.fbx` | Melee — Punches | 1,43 | No | `anim.combat.right_hook` / `PunchHookRight` |
| 34 | `Running Up Stairs.fbx` | Locomotion & Traversal | 0,83 | Sì | `anim.loco.running_up_stairs` |
| 35 | `Running.fbx` | Locomotion & Traversal | 0,73 | Sì | `anim.loco.running` / `Run` |
| 36 | `Sprint To Wall Climb.fbx` | Locomotion & Traversal | 2,17 | No | `anim.loco.sprint_wall_climb` |
| 37 | `Standard Walk.fbx` | Locomotion & Traversal | 1,17 | Sì | `anim.loco.standard_walk` / `Walk` |
| 38 | `Stunned.fbx` | Hit Reactions & Death | 2,13 | Sì | `anim.react.stunned` / `Stunned` |
| 39 | `Victory.fbx` | Interaction & Emotes | 8,53 | No | `anim.action.victory` / `DialogueVictory` |
