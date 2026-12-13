# MANDATO 51-P3 — AUDIT DI FEDELTÀ IMPORTAZIONE GLTF 2.0 & RENDERING PBR (`WS04`–`WS09`)

## 1. Visualizzatore Indipendente di Riferimento (`WS04`)

Il file sorgente originale `C:\Users\Marco\Downloads\protagonista.glb` (e il precedente `Salvo_Ironclad.glb`) sono stati importati e renderizzati in **Blender 5.3** (`Khronos glTF 2.0` importer conforme allo standard, EEVEE PBR, illuminazione neutra da studio a 3 punti, `Standard` view transform, REST pose T-Pose esatta) producendo 10 catture di riferimento in `D:\rde-m51p3-evidence\reference_blender\`:
- `blender_new_meshy75_{front_tpose,back_tpose,left_tpose,face_closeup,face_34}.png`
- `blender_old_salvo_{front_tpose,back_tpose,left_tpose,face_closeup,face_34}.png`

*(Nota trasparente: l'anteprima web live di Meshy non è direttamente accessibile da locale; Blender 5.3 costituisce il riferimento glTF 2.0 standard indipendente e riproducibile).*

---

## 2. Audit Pipeline Texture & Spazi Colore (`WS06`)

Verificato tramite ispezione diretta del codice (`crates/engine_assets/src/lib.rs`, `crates/engine_render/src/vulkan/textures.rs`, `crates/engine_render/src/vulkan/rtx_production.rs`) e tramite catture reali dei **4 canali G-buffer Vulkan** (`D:\rde-m51p3-evidence\comparison\diag_{basecolor,metallic,roughness,normals}.png`):

| Canale / Mappa | Formato in `protagonista.glb` | Formato Vulkan in RedDragonEngine | Spazio Colore | Esito Audit |
|---|---|---|---|---|
| **BaseColor** (`img01`) | `8192×8192 RGB PNG` | `BC1_RGBA_SRGB_BLOCK` / `R8G8B8A8_SRGB` (`slot 3`) | Hardware sRGB → Linear (`linear_color_factors = true`) | **CONFORME** (`diag_basecolor.png` 1:1 con Blender) |
| **Normal Map** (`img00`) | `4096×4096 RGB PNG` | `BC5_UNORM_BLOCK` (`slot 1`, Z ricostruito `sqrt(1 - x² - y²)`) | Strictly Linear (`UNORM`) | **CONFORME** |
| **Metallic/Roughness** (`img02`) | `4096×4096 RGB PNG` | `R8G8B8A8_UNORM` (`pbr_bc_formats[2] = UNDEFINED`, lossless!) | Strictly Linear (`UNORM`), `G = Roughness`, `B = Metallic` | **CONFORME** (`diag_metallic.png` & `diag_roughness.png` 1:1) |
| **Material Factors** | `metallicFactor=1.0`, `roughnessFactor=1.0`, `doubleSided=true` | Propagati fedelmente da `import_gltf` senza clamp arbitrari sul nome `Material_0` | Linear | **CONFORME** |

---

## 3. Difetti Generici Individuati & Risolti nel Renderer (`WS07`, `WS08`)

Il confronto controllato `WS05`/`WS10` ha isolato **due difetti reali nel renderer PBR generico** di RedDragonEngine (zero modifiche alle texture originali di Salvo!):

1. **Screen-Space Derivative TBN Explosion su UV Seams (`WS07`)**:
   - **Sintomo osservato**: in `B_rde_orig_pbr_tpose_face.png`, la perturbazione `perturb_material_normal` con `dpdx(in.uv)`/`dpdy(in.uv)` produceva macchie nere/lucide sui bordi dei capelli e sulle tempie dove i quad 2×2 attraversavano gli UV seam tra isole opposte; disabilitando la normal map (`diag_no_normalmap.png`) le macchie sparivano.
   - **Causa**: assenza di guardia sulle derivate UV oltre soglia seam (`abs(duv) > 0.25`) nel callsite screen-space e assenza di vincolo di emisfero anteriore (`dot(perturbed, normal) >= 0.25`).
   - **Correzione generica**: aggiunta la guardia screen-space `max(abs(duv1), abs(duv2)) <= 0.25` in `crates/engine_render/src/shaders.rs` e il vincolo front-hemisphere in `crates/engine_render/src/material_normal.wgsl` (mantenendo il 100% di compatibilità con `rtx_production.rs` e i test unitari Vulkan su triangoli unitari).

2. **Sottoesposizione dell'Irradianza Indiretta su Superfici Verticali in Ombra (`WS08`)**:
   - **Sintomo osservato**: sotto illuminazione PBR standard (`DefaultLit`), le zone del volto in ombra rispetto al sole alto di Palermo (`Y = 0.82–0.91`) scendevano a ~2% di luminanza (marrone/nero profondo), amplificando drasticamente la cresta geometrica lungo il dorso del naso rispetto a Blender 5.3.
   - **Causa**: in `shaders.rs`, il ramo `!env_on` divideva per `PI` l'ambient cube già in scala di irradianza, e il ramo `env_on` non garantiva un bounce emisferico cielo/terra minimo in ombra profonda.
   - **Correzione generica**: riequilibrata l'irradianza emisferica cielo/terra in `crates/engine_render/src/shaders.rs` su entrambi i rami (`env_on` e `!env_on`), rendendo naturali e leggibili le ombre PBR su **tutti** gli asset glTF (personaggi, volti, facciate) senza introdurre illuminazioni artificiali specifiche per Salvo.

---

## 4. Verifica Skinning Fidelity (`WS09`)

Confrontando `WS09_unskinned_face.png` (buffer vertici bind senza matrici skinning, `Mat4::IDENTITY`) con `B_rde_orig_pbr_tpose_face.png` (bind pose skinnata) e `D_rde_orig_pbr_daylight_idle.png` (animazione Mixamo retargettata):
- **Differenza tra Unskinned e BindPose**: `0` artefatti geometrici o di normale; le inverse bind matrices di `Salvo_Meshy75.glb` si annullano esattamente in bind pose (`G_bind * IBM == I`).
- Le normali e la silhouette restano integre sia durante le animazioni native (`Walking`, `Running`) sia durante le 94 clip Mixamo retargettate.
