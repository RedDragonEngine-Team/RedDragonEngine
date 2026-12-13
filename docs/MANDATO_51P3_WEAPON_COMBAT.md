# MANDATO 51-P3 — COMBATTIMENTO, CHITARRA EXPLORER & ABILITÀ SPECIALI (`WS21`–`WS24`)

## 1. Character Controller & Fisica (`WS21`)

`Salvo_Meshy75.glb` condivide esattamente l'altezza reale di **`1,80 m`** (`scale = 1.000`), la posizione dei piedi (`Y = 0,00 m` a suola, caviglie a `0,188 m`) e il baricentro su `mixamorig:Hips` (`Y = 1,075 m`) del precedente Salvo:
- Capsule collider Rapier3D, step height sui marciapiedi di Piazza Noce, ground detection, Foot IK e camera 3ª persona/combattimento/lock-on mantengono calibrazione esatta senza modificare la scala del mondo.

---

## 2. Validazione Combattimento Melee & Abilità Speciali (`WS22`, `WS24`)

Tutte le meccaniche di combattimento data-driven sono verificate con il nuovo protagonista in `14_punch_hook.png`, `15_kick_flying.png`, `17_guitar_attack_slash.png` e nel video continuo `ws30_continuous_gameplay_new_salvo.mp4`:
- **Pugni & Calci (`combo_unarmed.json`)**: Jab, Cross, Hook, Uppercut, Front/Side/Roundhouse/Flying Kick con finestre `hit_window_open`/`close`, swept hit detection deduplicata, reazioni direzionali, parata (`[V]`) e schivata (`[Z]`).
- **Abilità Speciali Metal Anime (`abilities.json`)**: *Heavy Punch* (`[1]`/`RMB`), *Guitar Strike*, *Guitar Shockwave* (`[2]`) e *Scream of the Damned* (`[3]`) con VFX DragonFX, audio dedicato e camera dinamica.

---

## 3. Ciclo Completo Chitarra Explorer (`WS23` — 15 Step)

Il sistema generico `WeaponStateMachine` (12 stati) + `InstrumentGrip::fit` + Two-Hand `LeftHand` IK è stato ricalibrato sugli assi locali T-Pose di `Salvo_Meshy75.glb` (`Spine2`, `RightHand`, `LeftHand`):
- `back_socket` (`Spine2`): `local_offset = [0.02, -0.08, -0.22]`, `local_euler_deg = [0.0, 180.0, 32.0]`, `scale = 0.92` (`R_new^T * R_old ≈ I`, compatibilità diretta).
- `right_hand_socket` (`RightHand`): ricalibrato da `[-19.0, -50.6, 104.7]` (vecchio A-Pose) a **`local_offset = [0.014, -0.055, 0.251]`**, **`local_euler_deg = [-8.0, 48.5, 137.6]`**, `scale = 0.92` per compensare la rotazione di bind T-Pose del polso destro, ottenendo una presa rock a due mani pulita con mano destra sui pickup e mano sinistra sul manico (`16_guitar_equipped_ik.png`, `18_guitar_playing_concert.png`, `19_hud_new_meshy75_portrait.png`).

1. Chitarra nel mondo con rigid body fisico (`[X]` drop -> collider attivo).
2. Avvicinamento & prompt contestuale di interazione (`pickup_radius_m = 2,35 m`).
3. Raccolta animata (`[E]` `WeaponPickup`) ed equipaggiamento senza teletrasporto.
4. Riposizionamento sulla schiena (`02_rear_holstered.png` su `Spine2`).
5. Estrazione animata (`[R]` `WeaponDraw`, handoff event al `42%`) e impugnatura a due mani (`16_guitar_equipped_ik.png`).
6. Locomozione armata, attacchi e combo con chitarra (`17_guitar_attack_slash.png`, `combo_guitar.json`).
7. Esecuzione musicale 60 FPS (`[G]`, `18_guitar_playing_concert.png` in *Anime Concert*).
8. Rilascio fisico (`[X]`), recupero (`[E]`), salvataggio rapido (`[F5]`) e ricaricamento (`[F9]`) verificati nel video continuo `WS30` senza duplicazioni né sparizioni.
