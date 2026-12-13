# MANDATO 51-P2 — COMBATTIMENTO CORPO A CORPO, COMBO DATA-DRIVEN & COMBAT FEEL (`WS38`–`WS45`)

## 1. Consolidamento sul Combat Framework Canonico (`WS38`)

Riutilizzati integralmente `engine_gameplay::advanced_combat` (`ComboGraphAsset`, `CombatAttackNode`, `SweptHitResult`, `DirectionalHitReaction`, `DefenseActionState`) e `UnifiedGameplaySession` (`SweptAttackWindow`, `DragonTargetingSystem`, `DragonNpcRuntime`), senza creare motori di combattimento duplicati.

---

## 2. Set Completo di Pugni e Calci Reali (`WS39`, `WS40`)

Ogni attacco utilizza una **clip scheletrica reale distinta** con anticipazione, finestra d'impatto, follow-through e recovery:

### Pugni (`WS39` — tasto `LMB` disarmato + `RMB` / `[1]` Heavy Punch)
1. **Jab Sinistro** (`PunchJabLeft` -> `EngineMixamo/Lead Jab.fbx`, socket `LeftHand`, `16` dmg, `0,40 s`).
2. **Diretto Destro** (`PunchCrossRight` -> `Salvo/cross_right.fbx`, socket `RightHand`, `21` dmg, `0,44 s`).
3. **Gancio Destro 60fps** (`PunchHookRight` -> `EngineMixamo/Hook Punch.fbx`, socket `RightHand`, `28` dmg, `0,52 s`).
4. **Gancio Sinistro / Gancio al Corpo / Gomito** (`PunchHookLeft`, `PunchBodyRight`, `PunchElbow` -> `Illegal Elbow Punch.fbx`).
5. **Montante Devastante / Heavy Punch** (`PunchUppercut` -> `Salvo/uppercut_right.fbx`, `48–52` dmg, knockback `9,5`, launch verticale `5,8`, hitstop `0,09 s`, camera shake `0,58`, VFX `NS_Skill_MetalUppercut`).

### Calci (`WS40` — tasto `[C]` / `KickAttack`)
1. **Calcio Frontale** (`KickFront` -> `Salvo/front_kick.fbx`, socket `RightFoot`, `24` dmg, `0,48 s`).
2. **Calcio Laterale** (`KickSide` -> `Salvo/side_kick_right.fbx`, `30` dmg, `0,52 s`).
3. **Calcio Circolare** (`KickRoundhouse` -> `Salvo/roundhouse_kick_right.fbx`, `36` dmg, `0,56 s`).
4. **Calcio Volante Finisher 60fps** (`KickFlying` -> `EngineMixamo/Flying Kick.fbx`, `48` dmg, knockback `11,5`, launch `3,2`, `0,66 s`).
5. **Calcio Basso, Spazzata & Rotante** (`KickLow` -> `Kick To The Groin.fbx`, `KickSweep` -> `sweep_kick.fbx`, `KickSpinning` -> `spinning_kick.fbx`).

---

## 3. Combo Data-Driven, Swept Hitbox, Reazioni Direzionali e Difesa (`WS41`–`WS45`)

- **Grafi Combo JSON validati (`WS41`)**:
  - `Content/Data/combos/combo_unarmed.json` (`combo_salvo_unarmed`: diramazioni `LightAttack`, `KickOrSpecial`, `HeavyAttack` tra `Jab -> Cross -> Hook -> Uppercut` e `Front Kick -> Roundhouse -> Flying Kick`).
  - `Content/Data/combos/combo_guitar.json` (`combo_explorer_guitar`: `Horizontal Swing -> Heavy Power-Chord Slash -> Vertical Smash / 360° Spin Finisher`).
  - Entrambi caricati e validati da `ComboGraphAsset::load_from_file` (schema v1).
- **Swept Hit Detection & Deduplicazione (`WS42`)**:
  - `SweptAttackWindow::step_and_sweep` e `evaluate_swept_capsule_hits` eseguono sweep continuo tra la posizione precedente e corrente del volume d'urto con filtro rigoroso del proprietario (`player_actor_id`) e registro `already_hit` che garantisce **un solo impatto per bersaglio per finestra d'attacco**.
- **Reazioni ai Colpi, Guardia e Schivata (`WS43`, `WS44`)**:
  - Classificazione direzionale (`FrontLight`, `HeadSnap`, `HeavyStagger`, `KnockdownFall`, `AirLaunch`, `DeathBack`) supportata dalle clip `HitHeadLight` (`Light Hit To Head.fbx`), `HitHeadHeavy` (`Head Hit.fbx`), `HitBody`, `HitStaggerBack`, `HitStunned` (`Stunned.fbx`), `KnockdownFall`, `GetUpFloor` e `Death` (`Dying.fbx`).
  - Guardia attiva (`[V]` -> `BlockCenter` / `BlockLeft`) e schivata con finestra di invulnerabilità (`[Z]` -> `DodgeRollForward` / `Dodge*`).
- **Anime Combat Feel (`WS45`)**:
  - Hitstop calibrato (`0,03 s` colpi rapidi .. `0,14 s` ultimate), trauma camera proporzionato, floating damage numbers critici/normali in spazio mondo, contatore combo con decadimento temporale, Ability Banner Metal Anime e feedback sonoro dedicato.
