# MANDATO 51-P3 — VALUTAZIONE TEMPLATE SCHELETRICO & COMPATIBILITÀ RIG (`WS03`, `WS12`, `WS16`)

## 1. Template Disponibili & Analisi Gerarchica (`WS03`)

In `C:\Users\Marco\Downloads\protagonista.glb` è presente un unico scheletro glTF 2.0 basato su nomenclatura **Mixamo standard** (`24` joint, `Armature` parent con scala `0.01`):

- **Catena assiale**: `mixamorig:Hips` → `Spine` → `Spine1` → `Spine2` → `Neck` → `Head` → `HeadTop_End`, più il joint facciale anteriore `headfront` (`pos = [0.004, 1.616, 0.122]`).
- **Arti superiori (T-Pose nativa)**:
  - `LeftShoulder` → `LeftArm` (`[+0.219, 1.463, -0.028]`) → `LeftForeArm` → `LeftHand` (`[+0.734, 1.438, -0.019]`).
  - `RightShoulder` → `RightArm` (`[-0.210, 1.459, -0.036]`) → `RightForeArm` → `RightHand` (`[-0.722, 1.442, -0.020]`).
  - Differenza verticale spalla-polso: appena `2,5 cm` (braccia orizzontali in **T-Pose reale**, contro i `47 cm` di caduta A-Pose del precedente `Salvo_Ironclad.glb`).
- **Arti inferiori**: `Left/RightUpLeg` → `Left/RightLeg` → `Left/RightFoot` (`Y = 0.188 m`) → `Left/RightToeBase`.
- **Template alternativi (MeshyRig / UE5)**: non presenti in `Downloads`; la baseline **Mixamo** risulta ideale perché garantisce mappatura 1:1 per nome normalizzato con tutta la libreria condivisa dell'engine (`39` clip FBX v7700 in `assets/animations/mixamo/`) e con le `41` clip aggiuntive di progetto in `Content/Animations/Salvo/`.

---

## 2. Verifica Retargeting World-Space & Assenza di Doppia Correzione T-Pose/A-Pose (`WS12`)

Il retargeter world-space introdotto in M51-P2 (`crates/engine_animation/src/retarget.rs::retarget_clip`) calcola automaticamente `r_align[di] = Quat::from_rotation_arc(dir_dst, dir_src)` tra i vettori degli arti in bind pose del sorgente e del target:
- Quando **sorgente (Mixamo FBX)** e **target (`Salvo_Meshy75.glb`)** sono entrambi in **T-Pose**, `dir_dst ≈ dir_src` ⇒ `r_align ≈ Quat::IDENTITY` (`< 2°` di correzione residua), quindi **non viene mai applicata una doppia correzione T-Pose/A-Pose**!
- `RetargetProfile::root_height_scale` viene calcolato in coordinate mondo (`dst_bind_globals` vs `src_bind_globals`), compensando automaticamente la scala `0.01` dell'`Armature` (`root_height_scale ≈ 1.05` su `Hips Y = 1.075 m`).
- I weapon socket esistenti (`Spine2` back holster, `RightHand` grip, `LeftHand` Two-Hand IK) risolvono gli stessi nomi ossei canonici senza alcuna modifica ai crate generici dell'engine.

---

## 3. Capacità Reali di Mani e Volto (`WS16`)

In conformità al principio *"Non dichiarare implementate funzionalità che la topologia non permette"*:
- **Mani / Dita**: `finger_bone_count = 0`. Le dita sono scolpite con migliore silhouette rispetto al precedente Salvo, ma appartengono all'unica mesh manifold chiusa senza ossa falangee dedicate. La presa sulla Chitarra Explorer utilizza quindi `RightHand` socket + `InstrumentGrip` + Two-Hand `LeftHand` IK.
- **Volto / Espressioni / Morph Target**: `morph_targets_total = 0`, `face_bone_count = 1` (`headfront`). Occhi e bocca non hanno bulbi o mandibola geometricamente separati; l'espressività in dialogo e combattimento resta gestita non distruttivamente tramite `headfront` + `Head`/`Neck` (`SecondaryMotionSolver` & `CharacterExpressionPreset`), preservando al 100% la nitidezza 8K del nuovo volto.
