# MANDATO 51-P3 — Confronto Rendering Controllato & Direzione Artistica Anime (WS10, WS17–WS20)

## 1. Metodologia di confronto controllato (`WS10`)

Per isolare esattamente ogni passaggio della pipeline grafica senza modificare le texture 8K/4K o la geometria del modello `Salvo_Meshy75.glb`, abbiamo catturato lo stesso personaggio in condizioni di camera, posa e illuminazione controllate lungo le configurazioni A–H richieste dal mandato:

| Configurazione | Motore / Modalità | Materiale | Evidenza | Note visive verificate |
|---|---|---|---|---|
| **A. Independent Viewer** | Blender 5.3 EEVEE/PBR studio | glTF 2.0 originale | `reference_blender/ref_m75_tpose_face.png`, `ref_m75_tpose_front.png` | Baseline standard Khronos glTF 2.0: pelle calda, occhi definiti, capelli castani con specular naturale, giacca nera opaca con borchie/catena metalliche. |
| **B. RDE PBR Originale (T-Pose)** | RedDragonEngine Vulkan (`DefaultLit`, `RDE_ORIGINAL_GLTF_MATERIAL=1`) | `gltf_orig_*` untouched | `comparison/B_rde_orig_pbr_tpose_front.png`, `B_rde_orig_pbr_tpose_face.png` | Dopo i fix generici `WS07`/`WS08` (TBN UV-seam guard + hemispherical irradiance balance), zero artefatti di normal mapping su volto/giacca; l'ombra portata dai capelli sulla fronte dipende dalla direzione del sole di Piazza Noce (`sun_casts_sh=true`). |
| **C. Diagnostica G-Buffer & Normali** | RedDragonEngine Vulkan (`RDE_CAPTURE_VIEW_MODE=1..4`, `RDE_DISABLE_NORMAL_MAPS=1`) | `gltf_orig_*` untouched | `comparison/diag_basecolor.png`, `diag_metallic.png`, `diag_roughness.png`, `diag_normals.png`, `diag_no_normalmap.png` | Confermata fedeltà 100%: `BaseColor` 8K in sRGB corretto, `Metallic` (`mr.b`) isolato su catena/borchie/fibbia, `Roughness` (`mr.g`) alta su pelle/pantaloni e bassa su metalli, `Normals` continue. |
| **D. RDE PBR Diurno (Idle)** | RedDragonEngine Vulkan (`DefaultLit`, Anime Daylight) | `gltf_orig_*` untouched | `comparison/D_rde_orig_pbr_daylight_idle.png`, `D_rde_orig_pbr_daylight_face.png` | Coerente con B; conferma identità di resa tra T-Pose statica e pose animate retargettate (`Idle`). |
| **E. RDE StylizedAnime (Texture Originali)** | RedDragonEngine Vulkan (`StylizedAnime`, `character_material: null`) | Texture 8K/4K embedded originali + shader anime | `comparison/E_rde_orig_tex_stylized_anime_face.png`, `E_rde_orig_tex_stylized_anime_idle.png` | **Resa ottimale approvata**: preserva integralmente la nitidezza 8K di occhi, sopracciglia, labbra e pelle del modello Meshy 7.5, aggiungendo cel-ramp morbido, rim light controllato e outline selettivo senza "bruciare" il volto né plastificare la giacca. |
| **F. RDE Anime Cinematic** | RedDragonEngine Vulkan (`StylizedAnime` + preset `Anime Cinematic`) | Texture 8K/4K originali | `comparison/F_rde_anime_cinematic_face.png` | Contrasto cinematografico con tonalità ombre controllate e leggibilità facciale preservata. |
| **G. Precedente Salvo 51-P2** | RedDragonEngine Vulkan (`StylizedAnime`) | `Salvo_Ironclad.glb` + maschere 51-P2 | `comparison/G_prev_salvo_51p2_idle.png`, `G_prev_salvo_51p2_face.png` | Confronto diretto a parità di camera/luci: il nuovo Meshy 7.5 supera nettamente il precedente per definizione oculare, anatomia facciale, micro-dettaglio di catena/borchie/cintura e naturalezza delle mani. |
| **H. Nuovo Salvo Meshy 7.5 (In-Game)** | RedDragonEngine Vulkan (`StylizedAnime`) | `Salvo_Meshy75.glb` | `shots/01_front_full.png` .. `shots/19_hud_new_meshy75_portrait.png` | Integrato non distruttivamente come protagonista predefinito in `protagonist.json`. |

### Strip comparativi affiancati
- Volto (A–G): `D:\rde-m51p3-evidence\comparison\strip_ws10_face_comparison.png`
- Corpo intero (A–G): `D:\rde-m51p3-evidence\comparison\strip_ws10_body_comparison.png`

## 2. Integrazione Materiali Anime (`WS17`–`WS18`)

- **Zero modifiche distruttive agli asset**: `protagonist.json` imposta `"character_material": null` e `"character_shading_model": "StylizedAnime"`. Le texture 8K/4K incorporate nel GLB non vengono sovrascritte né sostituite da vecchie maschere del modello 51-P2 (che avevano layout UV incompatibile).
- **Migliorie generiche nel renderer (`crates/engine_render/src/shaders.rs`, `material_normal.wgsl`)**:
  - Guardiano derivativo UV `max(abs(dpdx(uv)), abs(dpdy(uv))) <= 0.25` sul TBN screen-space per eliminare spike di normal mapping lungo le UV seam su qualsiasi mesh glTF.
  - Clamp front-hemisphere (`dot(perturbed, normal) >= 0.25`) in `material_normal.wgsl` per evitare inversioni di normale su silhouette curve.
  - Bilanciamento irradianza emisferica cielo/suolo (`env_on` e `!env_on`) e `lit_gain = mix(1.04, 0.94, anime_skin_w)` per evitare sovraesposizione della pelle chiara in pieno sole preservando il dettaglio 8K del volto.

## 3. Validazione negli 11 Preset Artistici (`WS19`)

Il nuovo protagonista è stato catturato e verificato in tutti gli 11 preset di illuminazione di `MetallariVsTruzzi` (`D:\rde-m51p3-evidence\shots\presets_ws19\`):

| # | Preset | File | Draw Call | Triangoli Scena | GPU Frame Time (ms) | Leggibilità Salvo |
|---|---|---|---:|---:|---:|---|
| 1 | Anime Daylight | `preset_01_anime_daylight.png` | 62 | 2,731,331 | 15.78 | Alta, pelle naturale senza clipping |
| 2 | Anime Golden Hour | `preset_02_anime_golden_hour.png` | 62 | 2,731,331 | 14.29 | Ottima separazione calda su capelli e giacca |
| 3 | Anime Overcast | `preset_03_anime_overcast.png` | 62 | 2,731,331 | 14.48 | Diffusione neutra fedele a Blender |
| 4 | Anime Night | `preset_04_anime_night.png` | 62 | 2,731,331 | 18.24 | Silhouette e volto leggibili grazie a fill/rim controllato |
| 5 | Anime Urban Neon | `preset_05_anime_urban_neon.png` | 62 | 2,731,331 | 13.49 | Accenti viola/magenta coerenti con identità metal |
| 6 | Anime Rain | `preset_06_anime_rain.png` | 62 | 2,731,331 | 14.50 | Contrasto freddo bilanciato su asfalto bagnato |
| 7 | Anime Concert | `preset_07_anime_concert.png` | 62 | 2,731,331 | 13.95 | Illuminazione da palco con rim light incisivo |
| 8 | Anime Combat | `preset_08_anime_combat.png` | 62 | 2,731,331 | 14.07 | Forte leggibilità figura/sfondo |
| 9 | Anime Dialogue | `preset_09_anime_dialogue.png` | 62 | 2,731,331 | 14.02 | Primo piano morbido su occhi e volto 8K |
| 10 | Anime Cinematic | `preset_10_anime_cinematic.png` | 62 | 2,731,331 | 14.13 | Grading cinematografico controllato |
| 11 | Anime Indoor | `preset_11_anime_indoor.png` | 62 | 2,731,331 | 14.07 | Illuminazione morbida senza aloni plastici |

## 4. Rigenerazione Ritratti HUD (`WS20`)

Dopo l'approvazione visiva di `E_rde_orig_tex_stylized_anime_face.png`, tutti e 5 i ritratti HUD di Salvo sono stati rigenerati dal nuovo protagonista Meshy 7.5 tramite camera dedicata nel renderer Vulkan con sfondo trasparente (chroma-key pulito) e sincronizzati sia nel progetto sia nella build standalone:

- `Content/UI/Icons/portrait_salvo_neutral.png`
- `Content/UI/Icons/portrait_salvo_combat.png`
- `Content/UI/Icons/portrait_salvo_hurt.png`
- `Content/UI/Icons/portrait_salvo_ultimate.png`
- `Content/UI/Icons/portrait_salvo_dialogue.png`

Verifica in-game con HUD Metal Anime: `D:\rde-m51p3-evidence\shots\19_hud_new_meshy75_portrait.png`.
