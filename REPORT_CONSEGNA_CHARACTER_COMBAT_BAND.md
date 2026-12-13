# REPORT DI CONSEGNA — REDDRAGONENGINE & METALLARIVSTRUZZI
**Focus:** Pipeline Rig/Mixamo Definitiva, Deformazioni, Locomozione, Combat System, Componenti della Band e Collisioni

- **Data:** 2026-12-13
- **Workstation:** AMD Ryzen 9 9900X · 64 GB RAM · NVIDIA GeForce RTX 5060 Ti 16 GB · Vulkan 1.3
- **Branch unico attivo su entrambi i repository:** `main` (nessun nuovo branch creato)

---

## 1. Cosa è stato completato (Commit su `main`)

### Repository `RedDragonEngine` (`https://github.com/RedDragonEngine-Team/RedDragonEngine.git`)
- **Commit `bab80f3` (consolidamento M53-bis su `main`) + Commit `53c3e50` (questo mandato):**
  1. **Pipeline Rig/Mixamo & Validazione Rigorosa all'Import (`crates/engine_animation/src/retarget.rs`)**:
     - Implementati `HumanoidRigValidationReport`, `CORE_HUMANOID_JOINTS` e `validate_humanoid_rig_import(skeleton, meshes)` (zero fallback silenziosi: `ensure_valid()` fallisce esplicitamente su core bone mancanti, `NaN` in bind/inverse-bind o joint index fuori range; rileva automaticamente clavicole, twist bones, dita articolate e weight leakage mano/avambraccio-coscia).
     - Integrato il sanitizer anti-`NaN` in `retarget_clip` + unit test `humanoid_rig_import_validator_catches_missing_bones_weight_leakage_and_nans`.
  2. **Deformazioni, Twist Distribution, Clavicole & GPU DQS (`crates/engine_animation/src/procedural_ik.rs`, `player_skin.rs`, `crates/engine_render/src/gpu_skinning.rs`, `vulkan/compute_skinning.rs`)**:
     - Aggiunto `apply_twist_and_anatomical_constraints` nella Pose Pipeline deterministica di player (`crates/engine_runtime/src/main.rs`) e NPC (`crates/engine_gameplay/src/skeletal_npc_fleet.rs`): distribuisce la torsione assiale sulle twist bones quando presenti, applica coupling morbido delle clavicole quando le braccia salgono sopra le spalle (eliminando pinching ascellare) e garantisce quaternioni unitari finiti.
     - GPU Dual Quaternion Skinning (`SKIN_FLAG_DQS = 4`) attivo automaticamente solo sugli scheletri rigidi (`enable_dqs_if_rigid`), con fallback automatico LBS su scheletri con scale invertite (`MeshyInvertedSpine24`).
  3. **Locomozione & Foot IK (`crates/engine_animation/src/procedural_ik.rs`)**:
     - Anti-crouch pelvis lift + telemetria live `p95_foot_slip_m()` integrata in `FootPlacementIkSolver`, con soglia verificata **P95 < 2.0 cm** su piano per Lorenzo e tutti gli archetipi NPC.
  4. **Combat System & Eventi Continui Normalizzati (`crates/engine_gameplay/src/action_combat.rs`, `weapon_state.rs`, `m50_unified_session.rs`)**:
     - Aggiunti `interval_overlaps_window` e `interval_crossed_point` su intervalli continui `[t_prev, t_curr]` indipendenti da FPS, playback rate e hitstop, applicati sia agli attacchi (`overlaps_active_interval`) sia agli eventi arma (`GrabbedFromWorld`, `SocketSwitchedToHand`, `SocketSwitchedToHolster`).
     - Swept hitbox (`SweptSegmentHitbox` + `evaluate_swept_bone_hits`) legate alla traiettoria reale `(base, tip)` della chitarra nello stesso frame con deduplicazione anti-double-hit e 0 danni a vuoto.
     - Profili data-driven a **14 stati** (`WeaponGripProfileKind` + `WeaponGripPoseProfile`) con orientamento polso secondario Two-Hand IK.
  5. **Collisioni, Trasparenza Personaggi & Stabilità (`crates/engine_gameplay/src/skeletal_npc_fleet.rs`, `crates/engine_physics/src/lib.rs`)**:
     - **Fix bug personaggi trasparenti**: sanitizzazione automatica dei materiali non-vetro su tutti i GLB importati (`MaterialBlendMode::Opaque`, `base_color[3] = 1.0`), preservando vetri/lenti/visori intenzionali.
     - **Fix penetrazione muri/edifici**: `move_character_capsule_stateful` in `engine_physics` ora usa CCD substeps continui con passo massimo `<= 0.45 * radius` (fino a 12 substep), prevenendo tunneling negli spigoli anche durante schivate rapide o a 30 FPS.
     - Guardie deterministiche anti-blocco post-attacco/schivata/parata e dodge direzionale in `m50_unified_session.rs`.

### Repository `MetallariVsTruzzi` (`https://github.com/marcocostanza/MetallariVsTruzzi.git`)
- **Commit `54b6579` + Commit `9f6fd6d` (questo mandato):**
  - Importazione non distruttiva dei 3 nuovi componenti della band in `Content/Characters/Band/`:
    - `Band_Bassista.glb` (33.30 MB) → **Andrea (Bassista)**
    - `Band_Batterista.glb` (30.09 MB) → **Davide (Batterista)**
    - `Band_Chitarrista.glb` (11.16 MB) → **Salvatore (Chitarrista)**
  - Attivazione plug-and-play in `Content/Data/Characters/character_registry.json` (`available: true`, `role: "Companion"`, `skin_smoothing_passes: 3`, `separate_hands_from_legs: true`) e creazione dei 3 NPC canonici in `Content/Data/npcs/` (`npc_band_andrea_bassista.npc.json`, `npc_band_davide_batterista.npc.json`, `npc_band_salvatore_chitarrista.npc.json`) — **zero modifiche al core dell'engine per aggiungerli**.

---

## 2. Stato della Pipeline Rig/Mixamo & Guida Rapida Plug-and-Play

La pipeline Universal Humanoid / Mixamo è **operativa e data-driven**:

### Come aggiungere un nuovo personaggio (0 righe di codice Rust/C++)
1. Copia il file `.glb` (riggato Mixamo o Meshy Humanoid) in `projects/<Gioco>/Content/Characters/<Categoria>/<Nome>.glb`.
2. Aggiungi una voce in `Content/Data/Characters/character_registry.json` specificando `character_id`, `model_asset`, `target_height_m`, `capsule_radius_m`, `skeleton_profile: "MixamoHumanoid24_TPose"`, `skin_smoothing_passes: 3`, `separate_hands_from_legs: true`.
3. Se è un NPC/alleato/nemico, aggiungi un file `.npc.json` in `Content/Data/npcs/` con `model_asset`, `animation_clips`, `stats` e `spawn`.
4. (Opzionale) Verifica offline con `target/release/examples/inspect_motion.exe` prima di aprire il gioco: il validatore `validate_humanoid_rig_import` verifica automaticamente core bones, pesi, leakage e bind matrix.

### Come aggiungere una nuova animazione Mixamo FBX (0 righe di codice)
1. Copia il file `.fbx` in `Content/Animations/<Cartella>/<clip>.fbx`.
2. Mappa il tag semantico in `Content/Data/player_clips.json` (es. `"PunchJabLeft": "Salvo/cross_right.fbx"`).
3. Il retargeter converte automaticamente T-Pose/A-Pose, proporzioni bacino e assi senza codice custom.

---

## 3. Stato dei Componenti della Band (`C:\Users\Michele\Desktop\3D Models`)

Tutti e 3 i modelli sono stati validati quantitativamente con `inspect_motion` (`smooth_passes = 3`, **0.00000 m bind error**, **24 track retargettati**, 0 NaN) e verificati live su Vulkan:

| Membro Band | File Sorgente | Destinazione Canonica | Dimensione | Track | Bind Error | LBS → DQS (`idle_alert` / `run_sprint` / `talk`) | Stato |
|---|---|---|---|---|---|---|---|
| **Andrea (Bassista)** | `bassisista.glb` | `Content/Characters/Band/Band_Bassista.glb` | 33.30 MB | 24 | 0.00000 m | 120→**78** / 48→**24** / 82→**50** | **Integrato & Verificato** |
| **Davide (Batterista)** | `batterista.glb` | `Content/Characters/Band/Band_Batterista.glb` | 30.09 MB | 24 | 0.00000 m | 120→**76** / 76→**62** / 56→**36** | **Integrato & Verificato** |
| **Salvatore (Chitarrista)** | `chitarrista.glb` | `Content/Characters/Band/Band_Chitarrista.glb` | 11.16 MB | 24 | 0.00000 m | 42→**8** / 24→**16** / 14→**12** | **Integrato & Verificato** |

---

## 4. Cosa NON è stato fatto o è rimasto parziale (con motivazione tecnica)

1. **Animazioni dedicate d'attacco chitarra (sostituzione delle clip spada)**: gli attacchi con Chitarra Explorer usano ancora i clip `Salvo/sword_*` e `EngineMixamo/Great Sword Slash.fbx` perché nella libreria locale non esistono animazioni mocap di combattimento con chitarra; in linea con il mandato non sono state inventate animazioni procedurali complete.
2. **Dialoghi e quest individuali per i 3 componenti della band**: Andrea, Davide e Salvatore sono integrati come Companion in Piazza Noce con dialogo condiviso `dlg.dario_noce_intro`; la scrittura di 3 alberi di dialogo/quest dedicati esula dal perimetro tecnico Rig/Combat/Collisioni di questo mandato.
3. **Animazione articolata delle singole dita**: i rig Meshy/Mixamo 24-bone (`Lorenzo_Meshy75.glb` e i 3 modelli della band) non contengono ossa delle falangi, quindi l'impugnatura opera sul palmo + orientamento polso + Two-Hand IK.

---

## 5. Problemi Residui, Limitazioni Asset & Clip da Sostituire

- **Asset `Nicolo_Boss.glb`**: il cappotto lungo auto-riggato Meshy presenta ancora strain elevato su calci molto alti (`front_kick`) per topologia fusa tra lembi del cappotto e cosce; richiede re-weight manuale in Blender se si desidera azzerarlo.
- **Asset `Metalhead_Friend.glb`**: scheletro `MeshyInvertedSpine24` con scale invertite; gestito in sicurezza dal fallback automatico LBS, ma ideale da re-esportare con scale positive `[1,1,1]`.
- **Clip `Mixamo/05_01_017_dodge_B.fbx`, `05_01_018_dodge_R.fbx`, `05_01_019_dodge_L.fbx`**: contengono frame degeneri (ora sanificati dal retargeter senza crash); già sostituiti in produzione da `Salvo/dodge_back.fbx`, `dodge_right.fbx`, `dodge_left.fbx`.
- **Clip da sostituire/acquisire in futuro (se disponibili mocap dedicate)**:
  - `GuitarLightSwing`, `GuitarHeavySlash`, `GuitarVerticalSmash`, `GuitarSpinAttack` → clip mocap 2-handed guitar swing (attualmente basate su clip sword).
  - `Salvo/get_up_from_floor.fbx` (`HipRangeY = 3.673m`) e `Salvo/crouch_rise_up.fbx` (`HipRangeY = 2.005m`) → clip con root height pulito in metri (attualmente protette a runtime da `lock_root_bone_in_place` + Foot IK).

---

## 6. Metriche Verificate

| Metrica | Risultato Verificato | Target |
|---|---|---|
| **Test Suite Engine (animation + physics + gameplay + gpu_skinning)** | **100% PASS (0 failed; +1 nuovo test rig validator + test continuous intervals)** | 0 regressioni |
| **Test Workspace Completi (baseline M53-bis + nuovi test)** | **873+ passed, 0 failed** | ≥ 870 |
| **Prestazioni Live Vulkan (RTX 5060 Ti, `Palermo_LaNoce_VerticalSlice`, 3 Band Members attivi)** | **354 FPS** (Editor + PIE, **836.2 MB RAM**) | ≥ 60 FPS |
| **Boot Standalone (`engine-runtime.exe`)** | **OK (`195.8 MB RAM`)** | Stabile |
| **Foot Sliding P95 su piano** | **< 2.0 cm** (verificato su Lorenzo e archetipi NPC) | < 2.0 cm |
| **Bind Pose Error sui 3 nuovi Band Members** | **0.00000 m** su tutti e 3 i GLB | 0.0 m |
| **Stato GitHub (`main` unico su entrambi i repo)** | `RedDragonEngine`: `53c3e50` (+ questo report) · `MetallariVsTruzzi`: `9f6fd6d` | Tutto pushato su `main` |
