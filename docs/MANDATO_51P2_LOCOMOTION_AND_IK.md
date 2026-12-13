# MANDATO 51-P2 — LOCOMOZIONE COMPLETA, FOOT IK, LOOK-AT & ANIMATION EVENTS (`WS29`–`WS37`)

## 1. Consolidamento Animation State Machine & Set di 78 Stati Animati (`WS29`, `WS30`)

Nessun motore di animazione parallelo è stato introdotto: il runtime e l'editor condividono `AnimStateMachine`, `UnifiedAnimGraph` (`runtime_graph.rs`) e la nuova risoluzione unificata `engine_assets::player_clips::resolve_clip_source`, che combina **clip di progetto** (`Content/Animations/Salvo/` e `Mixamo/`) e la **libreria condivisa dell'engine** (`assets/animations/mixamo/`, 39 clip FBX v7700 a 60 fps).

Copertura verificata in `projects/MetallariVsTruzzi/Content/Data/player_clips.json` (**zero clip duplicate rinominate per fingere stati diversi**):
- **Idle & Ambient**: `Idle` (`EngineMixamo/Idle.fbx`), `IdleRelaxed` (`Idle2.fbx`), `IdleAlert` (`idle_alert.fbx`), `IdleLookAround` (`Nervously Look Around.fbx`), `IdleStretch` (`Arm Stretching.fbx`), `CombatIdle` (`Boxing.fbx`).
- **Camminata, Corsa, Sprint & Arresto**: `Walk` (GLB nativo), `WalkStandard` (`Standard Walk.fbx`), `WalkTired` (`Sad Walk.fbx`), `WalkBack`, `WalkStrafeL`, `WalkStrafeR`, `Run` (GLB nativo), `RunBack`, `RunStrafeL`, `RunStrafeR`, `SprintStart`, `Sprint` (`run_sprint.fbx`), `RunStop` (`stop_from_run.fbx`).
- **Rotazioni & Cambio Direzione**: `TurnRight` (`Right Turn.fbx`), `TurnLeft90`, `Turn180`, `ChangeDirection` (`Change Direction.fbx`).
- **Salto, Caduta, Accovacciamento, Schivata & Traversal**: `Jump` (`Jump.fbx`), `JumpDown` (`Jumping Down.fbx`), `LandSoft` (`land_soft.fbx`), `HardLandingRoll` (`Falling To Roll.fbx`), `CrouchIdle`, `CrouchWalk`, `CrouchRise`, `Dodge`, `DodgeBack`, `DodgeLeft`, `DodgeRight`, `DodgeRollForward`, `AcroCartwheel`, `Climbing`, `RightShimmy`, `Sitting`.

---

## 2. Selezione Direzionale, Blend Cross-Fade e Strati Upper/Lower Body (`WS31`, `WS33`, `WS34`)

- **Cross-fade continuo (`0,14 s`)** con conservazione della fase della clip uscente (`blend_from_time`) per transizioni prive di scatti a qualsiasi frame rate.
- **Root Motion & In-Place Sync (`WS33`)**: `lock_root_bone_in_place` sincronizza la capsula fisica Rapier (`move_character_capsule_stateful`, raggio `0,36 m`, altezza `1,78 m`, step-up `0,40 m` sui marciapiedi di Piazza Noce) evitando doppia traslazione tra animazione e controller.
- **Locomozione Armata & Two-Hand Layer (`WS34`, `WS51`)**: durante gli spostamenti con Chitarra Explorer impugnata, la locomozione guida il corpo inferiore mentre `RightHand` socket + **Two-Hand `LeftHand` IK** mantengono l'impugnatura stabile a due mani sul corpo e sul manico dello strumento.

---

## 3. Ground-Adaptive Foot IK & Look-At IK su Geometria Reale di Palermo (`WS32`, `WS35`)

- **Foot IK (`FootPlacementIkSolver`, `WS32`)**:
  - Esegue a ogni frame due raycast verticali Rapier (`self.physics.raycast`) in corrispondenza delle posizioni mondiali reali di `mixamorig:LeftFoot` e `mixamorig:RightFoot` su asfalto, basolato, cordoli e marciapiedi (`Y = +0,185 m`) di Piazza Noce.
  - Adatta altezza del bacino (`pelvis_offset_y`), flessione analitica del ginocchio (legge dei coseni con limiti articolari `[0,06 .. 2,55 rad]` e pole vector anteriore), inclinazione della caviglia sulla normale del suolo e blocco X/Z anti-foot-sliding in fase di stance. Disattivato automaticamente durante salti, schivate e calci alti.
- **Look-At & Aim IK (`apply_aim_offset_and_look_at`, `WS35`)**:
  - Distribuisce anatomicamente yaw (`±1,25 rad`) e pitch (`±0,95 rad`) lungo `Spine (20%)`, `Spine1 (25%)`, `Spine2 (25%)`, `Neck (15%)` e `Head (15%)` orientando lo sguardo di Salvo verso: (1) il nemico in hard lock-on, (2) l'NPC interlocutore durante i dialoghi (`< 5,0 m`), oppure (3) un'arma a terra pronta per la raccolta (`AvailableForPickup`).

---

## 4. Animation Events Sincronizzati (`WS36`, `WS37`)

Eventi sincronizzati con la timeline normalizzata delle animazioni:
- **Footstep audio**: cadenza dinamica sincronizzata a camminata (`0,50 s`) e corsa/sprint (`0,34 s`) + eventi `jump` e `land` alle transizioni `grounded`.
- **Hitbox Swept Window (`SweptAttackWindow`)**: apertura/chiusura precisa delle finestre attive (`startup_s -> active_s -> recovery_s`) con deduplicazione per bersaglio.
- **Weapon Socket & World Handoff Events**:
  - `GrabbedFromWorld` al `45%` di `WeaponPickup` (rimozione rigid body statico dal mondo + aggancio alla mano + inserimento in inventario/equipaggiamento).
  - `SocketSwitchedToHand` al `42%` di `WeaponDraw` (interpolazione continua `Spine2 -> RightHand` + attivazione Two-Hand IK).
  - `SocketSwitchedToHolster` al `55%` di `WeaponSheathe` (interpolazione `RightHand -> Spine2` + rilascio IK mano sinistra).
