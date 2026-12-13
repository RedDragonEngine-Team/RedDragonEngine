# MANDATO 51-P2 — RIGGING, SKINNING, SECONDARY MOTION & DEFORMATION DEBUGGER (`WS21`–`WS28`)

## 1. Validazione Scheletrica e Correzione Asimmetria Pesi (`WS21`, `WS22`, `WS23`)

- **Validatore scheletrico canonico (`engine_animation::skinning::validate_skeleton`)**: verifica assenza di cicli gerarchici, indici padre fuori range, scale degeneri e trasformazioni non finite su tutti i `25` nodi (`Armature` + `24` joint `mixamorig:*` / `headfront`), incluso nel test di regressione `character_validator_and_zero_code_authoring_pass_on_real_and_authored_projects`.
- **Correzione generica del weight leakage spalle-torace (`repair_humanoid_torso_shoulder_weights`, `WS22`)**:
  - Nell'export originale Meshy, `mixamorig:Spine2` influenzava appena `72` vertici mentre `RightShoulder` catturava `2.981` vertici (sconfinando oltre il piano mediano sul petto e sul bavero sinistro).
  - La funzione generica `repair_humanoid_torso_shoulder_weights(mesh, skel)` rileva le coordinate bind-pose di `Hips`, `Spine1`, `Spine2`, `Neck`, `LeftShoulder` e `RightShoulder` ed opera esclusivamente sulla fascia toracica/pettorale superiore (`vy >= p_spine2.y - 0.05` e `|vx| <= 0.85 * arm_half_span`), senza mai alterare i vertici delle maniche o dell'orlo del girovita:
    1. Azzera e trasferisce su `Spine2`/`Spine1` ogni influenza controlaterale di `LeftShoulder`/`RightShoulder` (`x < -0,012 m` per la spalla destra, `x > +0,012 m` per la sinistra) all'interno della colonna toracica.
    2. Ribilancia progressivamente con decadimento quadratico i pesi clavicolari vicino allo sterno (`|x| < 0,62 * arm_half_span`) verso `Spine2` e rinormalizza rigorosamente tutti i vertici a somma `1,0` (`normalize_skin_weights`).
- **Dual Quaternion Skinning & GPU Compute Skinning (`WS23`)**:
  - `engine_animation::skinning::apply_dual_quaternion_skinning_vertices` disponibile con allineamento antipodale degli emisferi quaternione; il pipeline Vulkan esegue lo skinning in tempo reale con upload coerente delle palette matriciali senza collassi articolari su fendenti verticali, montanti e rotazioni a 360°.

---

## 2. Retargeting Produzione World-Space T-Pose → A-Pose Mixamo / FBX v7700 & v7400 (`WS24`)

- Consolidato il retargeting multi-versione (`fbx_binary_anim.rs` + `retarget.rs`) con **trasferimento rotazionale in world-space allineato alla direzione degli arti** (`G_dst_desired = G_src_anim * (G_src_bind^-1 * r_align * G_dst_bind)`):
  - Allinea automaticamente gli arti dallo scheletro sorgente Mixamo in **T-pose** (65 ossa FBX v7700 / v7400) allo scheletro Meshy in **A-pose** (`Salvo_Ironclad.glb`, larghezza `0,75 m`), ereditando l'allineamento dell'avambraccio sui polsi privi di falangi (`LeftHand`/`RightHand`) così da mantenere polsi rettilinei e gomiti anatomici.
  - Calcola `RetargetProfile::root_height_scale` in coordinate mondo (`dst_bind_globals` vs `src_bind_globals`), neutralizzando la differenza di unità tra `Armature` glTF a scala `0,01` (centimetri) e scheletri FBX normalizzati in metri (`root_height_scale = 1,00` anziché saturare a `4,00` nel solver di contatto dei piedi piantati).
  - Verificato dal test di regressione dedicato `tpose_to_apose_world_space_retargeting_aligns_arms_wrists_and_scaled_armature` in `crates/engine_animation/src/tests_advanced.rs`.
- Tutte le 39 clip della libreria condivisa mappano **22/22 tracce corporee** sullo scheletro di Salvo senza errori o deformazioni anomale.

---

## 3. Analisi Rig delle Dita e Rig Facciale (`WS25`, `WS26`)

- **Finger Rig (`WS25`)**: la mesh `Salvo_Ironclad.glb` presenta mani modellate come volume chiuso continuo (prive di separazione geometrica tra le singole dita). In conformità alla direttiva *"Non aggiungere ossa senza associarvi skin weights e animazioni realmente utilizzabili"*, non sono state inserite falangi fittizie che avrebbero lacerato i triangoli del dorso/palmo; la credibilità della presa su chitarra e armi è garantita dall'allineamento quaternionico completo di `RightHand` socket + **Two-Hand `LeftHand` IK** (`procedural_ik::apply_hand_ik`) lungo l'asse reale `+Y` del manico dell'Explorer (`[0.0, 0.44, -0.01]`).
- **Facial Rig (`WS26`)**: sfruttato in modo non distruttivo il 24° joint pesato presente nel modello (**`headfront`**, `36` vertici facciali anteriori) congiuntamente a `Head` e `Neck` tramite `SecondaryMotionSolver::apply_to_pose` e `CharacterExpressionPreset` (`9` stati espressivi + modulazione vocale durante i dialoghi), preservando l'integrità watertight della topologia del volto.

---

## 4. Movimento Secondario Spring-Bone e Deformation Debugger (`WS27`, `WS28`)

- **`engine_animation::secondary_motion::SecondaryMotionSolver` (`WS27`)**:
  - Integrazione sub-stepped incondizionatamente stabile a qualsiasi frame rate (`dt` suddiviso in step `≤ 8 ms`) con tre canali fisici smorzati (`hair_fringe`, `holster_strap`, `accessory_sway`), pilotati da velocità lineare, accelerazione (inerzia in salto/atterraggio/arresto), velocità angolare di imbardata, impulsi di combattimento e vento, con **guardia sferica anti-compenetrazione** (`min_pitch_rad`) e **LOD basato sulla distanza camera** (`18..38 m`, `WS78`).
- **Deformation Debugger integrato in Dragon Character Studio (`WS28`)**:
  - Visualizzazione gerarchia 3D dello scheletro, selezione live di ogni osso con conteggio vertici influenzati e generazione buffer heatmap RGBA (`compute_skin_weight_heatmap_colors`), metriche di allungamento/compressione degli spigoli (`inspect_mesh_deformation`), preview framing multi-angolo e turntable (`[F8]`).
