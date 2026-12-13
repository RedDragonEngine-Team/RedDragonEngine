# MANDATO 51-P2 — CHITARRA EXPLORER & SISTEMA ARMI GENERICO (`WS46`–`WS59`)

## 1. Macchina a Stati Generica `WeaponStateMachine` (`WS46`)

Implementata in `crates/engine_gameplay/src/weapon_state.rs` (100% agnostica rispetto al gioco e riutilizzabile per chitarre, mazze, aste microfono, spade e prop tattici), con tutti i **12 stati canonici**:
`World` → `AvailableForPickup` → `PickingUp` → `InInventory` / `Holstered` ↔ `Drawing` ↔ `Equipped` ↔ `Attacking` / `ReturningToHolster` / `Dropping` / `Thrown` / `Disabled`, più la modalità musicale `InstrumentPerformanceMode` (`Inactive`, `PlayingIdle`, `Strumming`, `PowerChord`, `Solo`, `Pose`).

Test unitario di ciclo completo verificato: `weapon_state::tests::weapon_lifecycle_world_pickup_draw_play_sheathe_drop_roundtrip`.

---

## 2. Raccolta Fisica, Socket, Estrazione/Riposizionamento e Two-Hand IK (`WS47`–`WS50`, `WS55`)

1. **Raccolta Fisica nel Mondo (`WS47` — tasto `[E]`)**:
   - Quando l'arma è a terra (`World`), l'avvicinamento entro `pickup_radius_m` (`2,35 m`) transita in `AvailableForPickup`. Premendo `[E]`, parte `PickingUp` (`Salvo/pick_up_object_floor.fbx`); all'evento sincronizzato `45%` (`GrabbedFromWorld`), il collider statico Rapier viene rimosso, l'oggetto entra in `InventoryContainer` + `EquipmentComponent["MainHand"]` e si aggancia fluidamente alla mano senza teletrasporto istantaneo.
2. **Socket Scheletrici & Estrazione/Riposizionamento Animati (`WS48`, `WS49`, `WS55` — tasto `[R]`)**:
   - **Back Socket**: `mixamorig:Spine2` (`offset [0.02, -0.08, -0.22]`, `euler [0°, 180°, 32°]`, `scale 0.92`) + oscillazione secondaria spring-bone della tracolla (`holster_socket_delta_quat`).
   - **Right Hand Socket**: `mixamorig:RightHand` (`offset [0.02, 0.04, 0.12]`, `euler [78°, 18°, -32°]`, `scale 0.92`).
   - **Estrazione (`Drawing`, `sword_draw_stance.fbx`)** e **Riposizionamento (`ReturningToHolster`, `sword_sheathe.fbx`)** interpolano continuamente posizione e quaternione tra `Spine2` e `RightHand` attorno agli eventi `SocketSwitchedToHand` (`42%`) e `SocketSwitchedToHolster` (`55%`), evitando qualsiasi duplicazione o salto visivo.
3. **Two-Hand Weapon IK sul Manico dell'Explorer (`WS50`)**:
   - L'asse del manico a 22 tasti di `mesh_v_guitar` si estende lungo `+Y` locale (`Y ∈ [0,24 .. 0,78 m]`).
   - `evaluate_world_attachment` calcola a ogni frame il punto di presa mondiale `pos + rot * [0.0, 0.44, -0.01]` (~8° tasto) e `engine_animation::procedural_ik::apply_hand_ik` risolve analiticamente `LeftArm` e `LeftForeArm` con pole vector `[-0.34, -0.26, -0.22]`, rilasciando automaticamente la seconda mano durante gli attacchi rotatori a una mano (`one_hand_override`).

---

## 3. Locomozione Armata, Attacchi Chitarra, Abilità Speciali e Musica a 60fps (`WS51`–`WS54`)

- **Locomozione Armata (`WS51`)**: Salvo cammina, corre, sprinta, esegue strafe, salta e schiva mantenendo l'impugnatura a due mani sull'Explorer.
- **Attacchi Distinti con la Chitarra (`WS52`)**:
  - `GuitarLightSwing` (`Standing_Melee_Attack_Horizontal.fbx`)
  - `GuitarHeavySlash` (`EngineMixamo/Great Sword Slash.fbx` — 60 fps)
  - `GuitarVerticalSmash` (`Salvo/sword_overhead_strike.fbx`)
  - `GuitarSpinAttack` (`Salvo/sword_spinning_slash.fbx`)
  - `GuitarDiagonalSlash` (`Salvo/sword_slash_diagonal_down.fbx`)
  - `GuitarJumpAttack` (`EngineMixamo/Jump Attack.fbx` — 60 fps)
  - `GuitarComboFinisher` (`Salvo/sword_combo_slash_thrust.fbx`)
- **Abilità Speciali (`WS53` — tasti `[1]..[4]`)**:
  - `[1] Heavy Punch` (`uppercut_right.fbx` + `NS_Skill_MetalUppercut`)
  - `[2] Guitar Strike` (`Great Sword Slash.fbx` + scia anime `NS_Skill_PowerChordSlash`)
  - `[3] Guitar Shockwave / Onda Growl` (`sword_spinning_slash.fbx` + onda radiale viola `NS_Skill_MetalGrowl`, raggio `7,5 m`, knockback `18,5`)
  - `[4] Scream of the Damned` (`EngineMixamo/Singing.fbx` 60 fps + espressione `Shouting` + `NS_Skill_ScreamOfTheDamned` con aura viola, note musicali, teschio energetico e shockwave `11,0 m`, `168` base dmg)
- **Suonare la Chitarra (`WS54` — tasto `[G]`)**:
  - Attiva `EngineMixamo/Guitar Playing.fbx` e `EngineMixamo/Guitar Playing2.fbx` (60 fps reali) con Two-Hand IK sul manico (`weight = 0,85`), audio riff metal e particelle musicali, interrompendosi istantaneamente se il giocatore attacca o schiva.

---

## 4. Rilascio Fisico, Collisioni, Persistenza Save/Load e Seconda Arma (`WS56`–`WS59`)

- **Rilascio e Recupero (`WS56`, `WS57` — tasto `[X]`)**: sgancia la chitarra dallo scheletro, la posiziona sul suolo davanti a Salvo (`ground_y + 0,10 m`), riattiva il collider Rapier (`world_body_active = true`) per la nuova raccolta con `[E]` e lo rimuove immediatamente all'equipaggiamento così che l'arma impugnata non spinga mai il proprietario.
- **Persistenza Save/Load (`WS58` — `F5` / `F9`)**: l'intero vettore `weapons` e `active_weapon_idx` sono serializzati atomicamente in `WorldStateStore["dragon.weapons_state_json"]` all'interno di `UnifiedM50SavePayload`, preservando possesso, stato equipaggiato/riposto o coordinate a terra senza duplicazioni né sparizioni.
- **Authoring & Seconda Arma Generica di Test (`WS59`)**: oltre a `Content/Data/weapons/explorer_guitar.weapon.json`, è configurata e spawnata nel mondo `Content/Data/weapons/stage_mic_stand.weapon.json` (`Asta Microfono Heavy Stage`, `Prop_StageMicStand_TestWeapon`), raccoglibile ed equipaggiabile con la medesima `WeaponStateMachine` senza codice specifico.
