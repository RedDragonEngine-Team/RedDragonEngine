# MANDATO 48 — Executive Summary

**Hardware di riferimento:** NVIDIA GeForce RTX 3060 12 GB, Intel Core i7-8700K, 32 GB RAM, Windows 11, Vulkan 1.3.  
**Galleria visiva locale:** `D:\rde-m48-evidence\INDICE_M48.html` (e `M48.html`).  
**Handoff tecnico dettagliato:** [MANDATO_48_HANDOFF.md](MANDATO_48_HANDOFF.md).

## Risultati chiave consolidati
1. **Audit, Baseline e Regressioni M47 (`WS00–WS04`)**:
   - Matrice completa delle tecnologie ([MANDATO_48_FEATURE_MATRIX.md](MANDATO_48_FEATURE_MATRIX.md)) e baseline multi-risoluzione ([MANDATO_48_BASELINE.md](MANDATO_48_BASELINE.md)).
   - White Furnace portato da `+3,5%` a `<= +1,5%` tramite accoppiamento reciproco Kulla-Conty + Gauss-Legendre ([MANDATO_48_PHYSICAL_VALIDATION.md](MANDATO_48_PHYSICAL_VALIDATION.md)).
   - Hi-Z esteso a indici draw 32-bit (`> 65.535` draw item) e invalidazione cache AABB per geometria dinamica/skinning/morph.
2. **DragonGI Production (`WS05–WS15`)**:
   - DDGI con probe relocation GPU, classificazione 6 stati, clipmap toroidali a 3 livelli, multi-volume OBB, scheduler adattivo e Shared Radiance Cache da 65.536 celle (`~78–80%` hit rate).
   - **Light leaking (`WS12`)**: ridotto da `20,5%` (M47) a **`0,0008%`** nella scena `11_two_rooms_door_closed`.
3. **ReSTIR DI, Emissive Lighting & Clustered Overflow (`WS16–WS24`)**:
   - ReSTIR DI live su Vulkan (`restir_di.wgsl`) con CSR `LightGrid`, Vose `AliasTable`, visibilità hardware `rayQuery`, temporal/spatial reuse, composizione post-SVGF (`-1,9%` bias a 1.024 luci, `-3,4%` a 8.192 luci).
   - Proxy emissivi planari e volumetrici con filtro NEE anti double-count e offset della faccia verso il ricevitore (`2141235`).
   - Budget adattivo Clustered Lighting (`128..512` luci/tile) + modalità `RDE_TILE_CAP=reference` zero-drop.
   - ReSTIR GI mantenuto onestamente `CPU_REFERENCE_ONLY` ([MANDATO_48_RESTIR_GI_REPORT.md](MANDATO_48_RESTIR_GI_REPORT.md)).
4. **Path Tracer di riferimento e metriche HDR (`WS25–WS28`)**:
   - `DragonPathTracer` con AOV separati (`total`, `emission`, `direct`, `indirect`), confronto lineare HDR (`image_metrics::compare_hdr_linear`), heatmap di errore e verifica di convergenza 64–4.096 SPP ([MANDATO_48_HDR_METRICS.md](MANDATO_48_HDR_METRICS.md), [MANDATO_48_PT_CONVERGENCE.md](MANDATO_48_PT_CONVERGENCE.md)).
5. **Denoising, Stabilità Temporale, RTX Scaling & Studio (`WS29–WS49`)**:
   - SVGF con rifiuto normali opposte e reset storia su camera cut / cambio FOV; SSR con rinormalizzazione sui bordi viewport.
   - `PersistentRtxEngine` collegato a `render_scale < 0.995` tramite percorso ricostruito `tsr_out_target` (`35e7f23`).
   - NVIDIA NRD documentato come `BLOCKED` ([MANDATO_48_NRD_STATUS.md](MANDATO_48_NRD_STATUS.md)).
   - Dragon Graphics Studio collegato ai parametri Vulkan reali, preset e salvataggio locale ([MANDATO_48_STUDIO.md](MANDATO_48_STUDIO.md)).
6. **Validazione e Soak (`WS53–WS56`)**:
   - Workspace test suite verde (zero test falliti).
   - Campagne Vulkan Validation Layers con zero errori.
   - Limiti residui prestazionali (Living Room RTX 1080p nativo ~34,7 FPS con `secondary_shadows = true`, 4K Raster 30,45 ms) e gap di energia indiretta sulla Cornell Box documentati senza alterazioni artificiali in [MANDATO_48_HANDOFF.md](MANDATO_48_HANDOFF.md).
