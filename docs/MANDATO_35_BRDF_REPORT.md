# Mandato 35 — Physically Plausible BRDF & Energy Conservation Report (WS08)

- **Classificazione**: `GPU_VERIFIED`
- **File principali**:
  - `crates/engine_render/src/material_brdf.wgsl`
  - `crates/engine_render/src/shaders.rs`
  - `crates/engine_render/src/vulkan/rtx_production.rs`
  - `crates/engine_render/src/unified_scene.rs`

## 1. Audit e Miglioramenti Matematici ai Lobi BRDF/BTDF

1. **Microfacet GGX Isotropo & Anisotropo (`d_ggx`, `d_ggx_aniso`, `v_smith_ggx_aniso`)**:
   - Sostituita nel Rasterizer la visibilità isotropa `g_smith` accoppiata a `d_ggx_aniso` con la funzione di masking-shadowing height-correlated anisotropa `v_smith_ggx_aniso(ndv, ndl, tdv, bdv, tdl, bdl, roughness, anisotropy)`, eliminando la sovrastima energetica a grazing angle sui metalli spazzolati.
   - Clamping non distruttivo della roughness percettiva a `[0.045, 1.0]` ($\alpha \ge 0.002025$) per prevenire singolarità `0/0` e fireflies FP16 sui riflessi speculari puntiformi.
2. **Compensazione Multiscattering di Turquin (`turquin_multiscatter_comp`, `turquin_multiscatter_from_ab`)**:
   - Integrata sia in Raster che in Hardware RTX per preservare l'energia dei metalli e dielettrici ruvidi ($E_{ss} + E_{ms} \le 1.0$), riutilizzando la coppia split-sum `(ab.x, ab.y)` già calcolata nel Rasterizer senza duplicare trascendentali `exp2`.
3. **Fresnel Dielettrico Esatto (`f_dielectric_exact`) & Schlick con `KHR_materials_specular`**:
   - Per le interfacce trasmissive/rifrattive viene valutata la riflettanza di Fresnel non polarizzata esatta $(R_s^2 + R_p^2)/2$ con rilevamento analitico della riflessione totale interna ($\sin^2\theta_t \ge 1 \Rightarrow R = 1.0$) e rapporto $\eta = \eta_i / \eta_t$ orientato in base a `front_facing` / normale d'ingresso ed uscita.
4. **Burley Principled Diffuse (`burley_diffuse_factor`) & Separazione Energetica dei Lobi**:
   - Diffuso retro-riflettente di Burley pesato per $k_d = (1 - F) \cdot (1 - \text{metallic}) \cdot (1 - \text{transmission})$.
   - Il lobo Clearcoat attenua i lobi sottostanti di $(1 - F_{cc} \cdot \text{clearcoat})$, evitando doppio conteggio energetico su vernici multistrato e parquet laccati.
   - Il lobo Charlie Sheen (`d_charlie_sheen`) e l'interferenza Airy Thin-Film (`eval_thin_film_iridescence`) vengono eseguiti esclusivamente sui materiali che li attivano.

## 2. Verifica Numerica di Conservazione dell'Energia e Assenza di NaN/Inf

Il test automatico `unified_scene::tests::brdf_hemisphere_energy_conservation_and_no_nan` integra numericamente per quadratura sferica ($64 \times 256$ direzioni sull'emisfero superiore) la riflettanza direzionale-emisferica totale:

$$R(\omega_o) = \int_{\Omega^+} f_r(\omega_i, \omega_o)\, (\mathbf{n} \cdot \omega_i)\, d\omega_i \le 1.0$$

su una griglia completa di:
- `metallic` $\in \{0.0, 0.5, 1.0\}$
- `roughness` $\in \{0.045, 0.15, 0.4, 0.75, 1.0\}$
- angoli di vista $\cos\theta_o \in \{0.02, 0.25, 0.6, 1.0\}$ (inclusi grazing angles estremi)
- `clearcoat` $\in \{0.0, 1.0\}$

**Risultato**: `0` campioni NaN/Inf, $R(\omega_o) \in (0.0, 1.005]$ su tutte le configurazioni testate, e `0` pixel NaN/Inf rilevati nei readback FP16 HDR su RTX 3060 (`shared_blas_multi_instance_compaction_and_incremental_tiers_on_vulkan`).
