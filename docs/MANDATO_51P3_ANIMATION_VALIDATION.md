# MANDATO 51-P3 — VALIDAZIONE ANIMAZIONI NATIVE, LIBRERIA CONDIVISA & DEFORMAZIONI (`WS13`, `WS14`, `WS15`)

## 1. Animazioni Native Incorporate nel GLB (`WS13`)

`Salvo_Meshy75.glb` incorpora 2 clip native sullo scheletro a 24 ossa `mixamorig:*`:
- **`Running`** (`0,6333 s`, `48` canali, `13_run_native.png`): ciclo fluido, velocità coerente con il controller fisico, zero foot sliding anomalo e mani pulite (risolto il difetto della mano destra a punta visibile sul vecchio `Salvo_Ironclad.glb` in Blender).
- **`Walking`** (`1,0333 s`, `48` canali, `12_walk_native.png`): passo naturale, bacino stabile, allineamento coerente con il riferimento indipendente Blender 5.3.

---

## 2. Classificazione Trasparente della Libreria Animazioni (`WS14`)

In conformità al requisito *"Distinguere clip uniche, alias, varianti, animazioni procedurali, animazioni realmente utilizzate e animazioni mancanti"*:

| Categoria | Conteggio | Sorgente / Dettaglio |
|---|---|---|
| **Animazioni Native Embedded (GLB)** | **2** | `Walking`, `Running` dentro `Salvo_Meshy75.glb` |
| **Libreria Condivisa Engine Mixamo (FBX v7700 60 FPS)** | **39** | `assets/animations/mixamo/*.fbx` (`39/39` file unici, 22/22 tracce retargettate) |
| **Clip Dedicate Progetto (FBX v7400)** | **41** | `Content/Animations/Salvo/*.fbx` (locomozione direzionale, crouch, dodge, calci, pugni, fendenti, draw/sheathe/pickup) |
| **Mapping Attivi in `player_clips.json`** | **94** | Coprono `80` file sorgenti unici + `14` alias semantici di stato (es. `IdleCombat`, `HitLeft`/`HitRight`, `GuitarLightSwing`/`GuitarHeavySlash`) |
| **Layer Procedurali / IK Attivi in Runtime** | **4** | Rapier3D Foot IK, Two-Hand `LeftHand` Weapon IK + `InstrumentGrip::fit`, Look-At IK, `SecondaryMotionSolver` spring-bone |
| **Animazioni Mancanti / Limitate dalla Topologia** | **2 ambiti** | Animazioni falangee dita (`0` finger bones) e blendshape FACS facciali (`0` morph targets) — documentate in `MANDATO_51P3_REMAINING_LIMITATIONS.md` |

---

## 3. Validazione Deformazioni & Isolamento Mani/Cosce (`WS15`)

Verificate tutte le fasi critiche (T-Pose, Idle, Walk, Run, Sprint, Jump, Crouch, Dodge, Punch, Kick, Guitar Equipped/Slash/Playing):
- **`separate_hands_from_legs` + `smooth_weights (5 pass)` + `StrainLimiter`**: preservati e applicati automaticamente a `Salvo_Meshy75.glb` (`protagonist.json`), prevenendo qualsiasi trazione delle cosce sulle mani durante pugni, calci e sprint e contenendo lo strain locale post-IK lungo gli UV seam saldati.
- **T-Pose nativa**: poiché `Salvo_Meshy75.glb` nasce già in T-Pose orizzontale (`width = 1,99 m`), il retargeter world-space applica un offset `r_align ≈ I` (`< 2°`), eliminando completamente le tensioni su spalle, ascelle, gomiti e polsi durante le 94 clip.
