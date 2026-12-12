# MANDATO 43 — WS02: True Dynamic Global Illumination & Off-Screen Light Transport

**Worktree:** `D:\RedDragonEngine-M42` (`feature/mandato-43-advanced-light-transport`)  
**Evidenze:** `D:\rde-m43-evidence\gi_on`, `D:\rde-m43-evidence\gi_off`, `D:\rde-m43-evidence\debug_indirect`, `D:\rde-m43-evidence\comparisons`

---

## 1. Superamento del Limite Screen-Space M42

Nel Mandato 42 il termine `local_bounce` in `raster_resolve.wgsl` raccoglieva campioni esclusivamente dal buffer di profondità e colore dello schermo corrente:
- Qualsiasi sorgente luminosa, parete colorata o oggetto emissivo **fuori dall'inquadratura** produceva contributo indiretto nullo.
- Mancava una verifica geometrica di visibilità 3D capace di distinguere una porta chiusa da una porta aperta tra due stanze comunicanti.

## 2. Architettura Ibrida M43 a Due Livelli senza Doppio Conteggio Energetico

In M43 (`render_frame.rs`, `scene_uniforms.wgsl`, `shaders.rs`, `raster_resolve.wgsl`) abbiamo implementato una pipeline GI dinamica in tempo reale progettata specificamente per il budget della RTX 3060:

1. **Livello 1 — World-Space Dynamic Bounce Probe Volume + Kay-Kajiya Slab Occluders (`eval_world_dynamic_gi`)**:
   - Ogni frame `render_frame.rs` ispeziona l'intera scena 3D (`cached_draw_items` + `cached_lights.local_lights` + sole direzionale + mesh emissive), **100% indipendentemente dal frustum della camera**.
   - Costruisce fino a **8 probe virtuali di rimbalzo diffuso ed emissivo** (`gi_probe_pos_rad[8]`, `gi_probe_col_nrm[8]`) con orientamento emisferico della superficie riflettente e stabilizzazione temporale esponenziale (`isteresi = 0.75`, zero sfarfallio).
   - Estrae fino a **4 occlusori AABB dinamici** (`gi_occ_min[4]`, `gi_occ_max[4]`) dando priorità massima a porte (`prio = 0`) e pareti divisorie (`prio = 1`).
   - Nel fragment shader PBR (`shaders.rs`) e nella vista diagnostica `ViewportMode::IndirectDiffuse`, ogni pixel testa l'intersezione esatta segmento-AABB di Kay-Kajiya (`gi_segment_occluded`) tra il punto superficie e ciascuna probe: una porta chiusa blocca il trasporto indiretto tra stanze (`zero light leaking`), mentre l'apertura della porta lascia fluire istantaneamente il rimbalzo indiretto nella stanza adiacente.
2. **Livello 2 — Contact Bounce Locale Screen-Space Pre-Temporale (`local_bounce`)**:
   - Mantenuto per i micro-dettagli di contatto ravvicinati (`< 1.6 m`), spostato in `compose_pre_temporal` (prima dell'accumulo TAA!) e modulato con peso complementare per distanza `1.0 - smoothstep(0.45, 1.60, dist)` per evitare la duplicazione energetica con le probe 3D world-space.

---

## 3. Validazione Sperimentale sulle Scene Obbligatorie

Metriche estratte da `D:\rde-m43-evidence\batch1_analysis.json` (`1920×1080`, `--release`):

| Scena di Validazione | Condizione A | Condizione B | Luma Media A (`0–255`) | Luma Media B (`0–255`) | Delta MAD Luma | Pixel Alterati (`> 4`) | Gradiente Orizzontale (`A -> B`) |
|---|---|---|---:|---:|---:|---:|---:|
| **`10_cornell_offscreen_gi`** *(sorgenti + pannello emissivo dietro la camera, `z = +3.35..4.1 > z_cam = +2.85`)* | GI OFF | **GI Dinamica M43 ON** | `129.515` | **`155.054`** | **`+25.567`** | **`84.39%`** | `0.400 -> 1.361` (**`3.40×`**) |
| **`11` vs `12_two_rooms_door_*`** *(luce confinata fuori schermo in Stanza A `R = 2.15 m`, camera in Stanza B)* | **Porta Chiusa** (`11`) | **Porta Aperta** (`12`) | `36.747` | **`57.240`** | **`+21.179`** | **`31.05%`** | `0.601 -> 1.333` (**`2.22×`**) |
| **`01_modern_living_room`** *(appartamento reale con finestra HDRI + lampade interne, `CineCameraActor0`)* | GI OFF | **GI Dinamica M43 ON** | `135.594` | **`146.605`** | **`+14.666`** | **`68.10%`** | `2.741 -> 3.080` (**`+12.3%`**) |

### Verifica Color Bleeding (Cornell Box EXR Lineare `.post.exr`)
- Faccia sinistra del blocco bianco centrale (esposta alla parete rossa fuori asse): RGB lineare medio **`[2.347, 2.252, 2.100]`** (dominante calda rossa misurabile `R/B = 1.118`).
- Faccia destra del blocco basso (esposta alla parete verde): equilibrio spostato verso il verde rispetto alla faccia sinistra (`G/R` cresce da `0.959` a `0.978`).
- Tutte le viste diagnostiche pure dell'illuminazione indiretta sono salvate in `D:\rde-m43-evidence\debug_indirect\screenshots\`.
