# MANDATO 35 — Unified Transparency & Physically Plausible Refraction Report (`WS16`, `WS17`)

## 1. Stato di Classificazione
- **Unified Transparency System (`AlphaMask`, `Translucent`, `Transmission`, Transparent Shadows) (`WS16`)**: **`GPU_VERIFIED` / `VISUALLY_VERIFIED` / `EDITOR_READY`**
- **Rifrazione Dielettrica a Doppia Interfaccia (Snell, Fresnel Esatto, TIR, Beer-Lambert) (`WS17`)**: **`GPU_VERIFIED` / `VISUALLY_VERIFIED`**
- **Caustiche Refractive Complete**: **`NOT_IMPLEMENTED` (solo ombre trasparenti colorate Beer-Lambert; nessuna focalizzazione fotonica/caustica dichiarata)**
- **File principali**:
  - [`crates/engine_render/src/material_brdf.wgsl`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/material_brdf.wgsl)
  - [`crates/engine_render/src/shaders.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/shaders.rs)
  - [`crates/engine_render/src/vulkan/rtx_production.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/vulkan/rtx_production.rs)
  - [`crates/engine_render/src/path_tracer.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/path_tracer.rs)

---

## 2. Tassonomia Unificata delle Trasparenze (`WS16`)

Nel Mandato 34 il vetro dielettrico (`transmission > 0`) e i materiali `Translucent` in RTX venivano marcati come geometria opaca o trattati come superfici puramente riflettenti, generando sfere e finestre opache nella scena *Water & Reflections*.

Nel Mandato 35 i materiali trasparenti sono distinti semanticamente in `CanonicalMaterialSemantic` (`unified_scene.rs`) e gestiti con percorsi dedicati nei tre renderer:

1. **Superfici `AlphaMask` (Fogliame, Griglie, Recinzioni, Hair Cards)**:
   - Depth test + depth write attivi in Raster con `discard` sotto `alpha_cutoff`.
   - In RTX, le istanze con `blend_mode == AlphaMask` vengono inserite nella TLAS con `GeometryInstanceFlagsKHR::FORCE_NO_OPAQUE`; il candidato di intersezione campiona l'alpha della texture `base_color` nel loop `rayQueryProceedKHR` e conferma il hit (`rayQueryConfirmIntersectionKHR`) solo se `alpha >= alpha_cutoff`, sia per i raggi primari sia per i raggi ombra.
2. **Superfici `Translucent` Sottili (Plastica semitrasparente, Decal, Particelle, Tessuti velati)**:
   - Blending alpha premoltiplicato / `opacity` con ordinamento back-to-front e `depth_write = false` nel pass trasparente Raster.
   - In RTX (`blend_mode == Translucent` con `transmission == 0`), un raggio di continuazione attraversa la superficie pesato per `(1 - opacity)` e combina il contributo locale illuminato con lo sfondo retrostante.
3. **Dielettrici Trasmissivi Fisici (`transmission > 0.01`: Vetro sottile, Vetro spesso, Vetro colorato, Acqua/Liquidi)**:
   - Separati dai semplici materiali `opacity < 1`: anche con `base_color.a == 1.0` (standard Khronos `KHR_materials_transmission`), la presenza di `transmission > 0` attiva la riflessione/trasmissione di Fresnel dielettrica e la rifrazione di Snell.

---

## 3. Rifrazione Dielettrica, TIR e Assorbimento di Beer-Lambert (`WS17`)

### 3.1 Equazioni Condivise (`f_dielectric_exact` + Snell + Beer-Lambert)
In tutti e tre i backend (Raster `material_brdf.wgsl`, RTX `PROD_RT_WGSL`, Path Tracer `path_tracer.rs`), la frazione riflessa vs trasmessa all'interfaccia aria/dielettrico ($\eta_i / \eta_t$) è governata dalle equazioni esatte di Fresnel non polarizzate:
$$\sin^2\theta_t = \eta^2 (1 - \cos^2\theta_i), \qquad R(\theta_i) = \frac{1}{2}\left[\left(\frac{\eta\cos\theta_i - \cos\theta_t}{\eta\cos\theta_i + \cos\theta_t}\right)^2 + \left(\frac{\cos\theta_i - \eta\cos\theta_t}{\cos\theta_i + \eta\cos\theta_t}\right)^2\right]$$
Quando $\sin^2\theta_t \ge 1$ (passaggio mezzo denso $\to$ aria con angolo superiore all'angolo critico $\theta_c = \arcsin(1/\text{IOR})$), si verifica la **Riflessione Interna Totale (TIR)** con $R = 1.0$.

L'attenuazione cromatica all'interno del volume di spessore $d$ (`KHR_materials_volume`) segue la legge di **Beer-Lambert**:
$$\mathbf{T}_{\text{vol}}(d) = \exp(-\boldsymbol{\sigma}_a \cdot d), \qquad \boldsymbol{\sigma}_a = -\frac{\ln(\max(\mathbf{c}_{\text{att}}, 10^{-4}))}{\max(d_{\text{att}}, 10^{-3})}$$

### 3.2 Comportamento Specifico nei Tre Backend
- **Hardware RTX (`PROD_RT_WGSL`) — Doppia Interfaccia Reale**:
  1. All'ingresso nel dielettrico ($\eta = 1 / \text{IOR}$), il raggio viene deflesso secondo `refract(V, N, 1.0 / ior)` (con perturbazione proporzionale a `roughness^2` per il *rough glass*).
  2. Un secondo `rayQueryEXT` cerca l'**interfaccia di uscita** della mesh (backface o parete opposta di sfere, bottiglie, blocchi di vetro).
  3. Se trova la faccia d'uscita a distanza reale $d_{\text{hit}}$, applica Beer-Lambert sulla corda effettiva $d_{\text{hit}}$ e rifrange nuovamente verso l'aria ($\eta = \text{IOR}$), gestendo la **TIR interna** se il raggio d'uscita supera l'angolo critico; per lastre single-sided (finestre prive di spessore geometrico), usa lo spessore parametrico `thickness` senza doppia deflessione angolare (*thin-walled glass*).
  4. Un terzo query campiona la scena reale dietro il vetro (geometria, texture, luci e HDRI), risolvendo definitivamente il bug delle sfere/finestre opache del Mandato 34.
- **CPU Path Tracer (`path_tracer.rs`)**:
  - Campionamento stocastico BSDF basato su $R(\theta_i)$ esatto con tracciamento multi-rimbalzo attraverso interfacce front/back (`front_face` tracking), TIR esatta e peso $\exp(-\boldsymbol{\sigma}_a \cdot t_{\text{hit}})$ lungo i segmenti interni al volume.
- **Raster (`shaders.rs`) — Approssimazione Documentata**:
  - Valuta `f_dielectric_exact`, devia il vettore di campionamento ambientale prefiltrato secondo `refract(-V, N, 1.0 / ior)` con LOD dipendente dalla roughness di trasmissione e applica l'assorbimento esponenziale di Beer-Lambert sullo spessore `thickness`, componendo il risultato in alpha-blend energeticamente conservativo con la riflessione speculare GGX + clearcoat.
- **Ombre Trasparenti (`WS16`)**:
  - Sia in RTX (`trace_shadow_transmittance` single-query senza esplosione del costo di traversal) sia nel Path Tracer (`trace_shadow_transmittance` BVH), i raggi ombra che incontrano vetro o superfici traslucide attenuano e colorano la luce trasmessa secondo $(1 - F_0) \cdot \text{transmission} \cdot \mathbf{T}_{\text{vol}}(\text{thickness})$ anziché produrre un'ombra completamente nera.
