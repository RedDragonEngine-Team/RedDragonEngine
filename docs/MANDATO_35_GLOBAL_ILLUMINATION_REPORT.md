# MANDATO 35 — Coherent Indirect Illumination Report (`WS15`)

## 1. Stato di Classificazione
- **Illuminazione Indiretta Coerente Raster IBL + Multi-Bounce Approx + Hardware Ray-Query GI (`WS15`)**: **`GPU_VERIFIED` / `VISUALLY_VERIFIED`**
- **DDGI Produttivo a Volumi di Probe Dinamici**: **`PARTIAL` (pianificato per Mandato 37 come da perimetro M35–M38)**
- **File principali**:
  - [`crates/engine_render/src/shaders.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/shaders.rs)
  - [`crates/engine_render/src/material_brdf.wgsl`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/material_brdf.wgsl)
  - [`crates/engine_render/src/vulkan/rtx_production.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/vulkan/rtx_production.rs)

---

## 2. Coerenza Energetica dell'Illuminazione Indiretta (`WS15`)

Senza anticipare impropriamente il sistema completo DDGI/ReSTIR del Mandato 37, il Mandato 35 ha eliminato i difetti energetici e visivi riscontrati negli interni e nelle scene urbane del Mandato 34:

1. **Eliminazione del Doppio Conteggio e della Perdita di Energia tra Diffuso e Speculare**:
   - Sia in Raster (`shaders.rs` + `material_brdf.wgsl`) sia in RTX (`PROD_RT_WGSL`) e nel Path Tracer (`path_tracer.rs`), il termine diffuso indiretto è modulato da $(1 - \text{metallic}) \cdot (1 - \text{transmission}) \cdot (1 - F_{\text{avg}})$, evitando che metalli o vetri sommino impropriamente irradianza diffusa ambientale sopra la riflessione speculare.
   - Per superfici ruvide ($\alpha > 0.3$), la compensazione multiscattering di Turquin $E_{\text{ms}} = 1 + F_0 \cdot (\frac{1}{E(\mu, \alpha)} - 1)$ recupera l'energia persa dal singolo rimbalzo microfaccettato GGX, impedendo l'inscurimento innaturale dei metalli satinati e delle vernici ruvide.
2. **Specular Occlusion Fisicamente Motivata (Lagarde / Frostbite)**:
   - Nel percorso Raster IBL, l'ambient occlusion `ao` non viene applicata solo al lobo diffuso (che lasciava riflessi ambientali luminosi irreali dentro cavità e sotto mobili), ma alimenta anche la **Specular Occlusion**:
     $$S_{\text{occ}}(N\cdot V, \text{ao}, \alpha) = \text{clamp}\!\left((N\cdot V + \text{ao})^{\exp2(-16\alpha - 1)} - 1 + \text{ao},\; 0,\; 1\right)$$
     migliorando sensibilmente il contact grounding negli angoli interni di `modernlivingroom.glb` senza aggiungere luci artificiali fittizie.
3. **Multi-Bounce Albedo Approximation & Contact Grounding**:
   - L'occlusione ambientale diffusa utilizza l'approssimazione multi-bounce dipendente dall'albedo di Jimenez (`gtaomultibounce`), preservando la saturazione cromatica nelle pieghe di tessuti, legno e pelle anziché virare verso un grigio sporco monocromatico.
4. **Hardware Ray-Query 1-Bounce Indirect Diffuse + Glossy Specular + Emissive Contribution (`PROD_RT_WGSL`)**:
   - In modalità Hardware RTX (`Balanced` / `Quality`), ogni pixel traccia raggi secondari cosine-weighted emisferici per l'indiretta diffusa e raggi VNDF/GGX per i riflessi speculari, valutando sul punto di impatto secondario:
     - L'albedo e la normal map world-space dell'istanza colpita (`MeshTriGpu` + `RtxInstanceGpu`).
     - L'illuminazione diretta ombrata della luce principale e delle **64 luci locali `KHR_lights_punctual`** (multi-bounce indiretto reale 1- rimbalzo + NEE).
     - Il contributo diretto delle **superfici emissive** colpite dai raggi secondari (con clamping anti-firefly conservativo).
   - Il segnale indiretto demodulato dall'albedo viene filtrato dal pass temporale SVGF/À-Trous in FP16 prima della rimodulazione finale in `PROD_HDR_RESOLVE_WGSL`, preservando la nitidezza delle texture 4K/8K.

---

## 3. Fenomeni Auditati e Corretti

| Fenomeno M34 | Causa Individuata | Correzione M35 |
|---|---|---|
| **Soffitti sovraesposti in RTX nell'appartamento** | Sostituzione cablata della luce `"Key"` con una Rect-light ad area amplificata in `rtx_production.rs` | Rimossa Rect-light fittizia; usate le `5` luci puntuali canoniche `KHR_lights_punctual` + IBL calibrata |
| **Superfici scure / personaggi sottoesposti in controluce** | Perdita di energia single-scatter GGX + assenza di multi-bounce AO e rim/SH coerente | Turquin multiscattering + multi-bounce AO + SH/HDRI lineare unificata |
| **Mancanza di contact lighting / riflessi flottanti negli angoli** | `ao` applicata solo al diffuso in Raster | Specular Occlusion di Lagarde accoppiata a $N\cdot V$ e roughness |
| **Light leaking negli interni RTX** | Bias di origine del raggio secondario troppo elevato lungo il raggio anziché lungo la normale geometrica | Offset robusto lungo la normale geometrica orientata `geom_n * eps` |

> **Perimetro M37**: I volumi dinamici multi-cascata **DDGI**, il resampling spazio-temporale **ReSTIR GI** e la validazione temporale multi-frame del denoiser restano esplicitamente assegnati al **Mandato 37**.
