# Mandato 22.04: DragonDenoise Ultimate

**Stato: `PARTIAL_IMPLEMENTATION`.** Prima correzione P0 nel percorso RTX production; nessuna integrazione NRD in questa tranche.

## Audit e correzione

Il pass [`cs_temporal_svgf`](../crates/engine_render/src/vulkan/rtx_production.rs) filtra un segnale HDR composito: bypass raw, due anelli spaziali con pesi di profondità/normale/luminanza e stima locale della varianza, quindi riproiezione camera, rigetto con profondità/normale e accumulo con storia fino a 48. L'albedo demodulata viene rimoltiplicata nel resolve. Non esistono in questo pass storie separate per diffuse, speculare, ombre e AO; la riproiezione usa la posizione attuale e non dimostra compensazione di oggetti o skinning in movimento.

Il raggio primario parte dal centro `(x + 0.5, y + 0.5)`, ma il denoiser confrontava la riproiezione con l'angolo `(x, y)`: a camera ferma la distanza apparente era `sqrt(0.5² + 0.5²) ≈ 0.707 px`, oltre la soglia `0.65 px`. Questo selezionava il ramo in movimento anche con storia valida, stringendo il clamp da `2.4σ` a `1.45σ` e alzando il peso corrente minimo da `0.045` a `0.24`. Adesso entrambe le decisioni usano lo stesso confronto da centro a centro, in [`svgf_reprojection.wgsl`](../crates/engine_render/src/vulkan/svgf_reprojection.wgsl). Il lookup storia e il rigetto disocclusioni sono invariati.

## Evidenze Vulkan

Su RTX 3060 il test compute `svgf_reprojection_motion_on_vulkan` ha eseguito il WGSL usato dal renderer: centro statico, spostamenti di mezzo pixel e un pixel in più direzioni, e casi ai lati della soglia. Anche i test opt-in GGX e nebbia sono passati. La fixture separata `--mandato22-04-denoise` usa il renderer effettivo: Cornell Box, camera e seed iniziale identici, **320×180**, preset **1 SPP**, 64 frame per serie, esposizione 1 e bloom spento. Il modo raw esegue il bypass dello stesso pass; il modo temporal attiva insieme il filtro spaziale e la storia.

| Frame | Delta medio RGB8 raw | Delta medio RGB8 con filtro e storia |
|---:|---:|---:|
| 1 | n/d | n/d |
| 4 | 17.280 | 5.349 |
| 8 | 18.130 | 2.107 |
| 16 | 17.622 | 1.769 |
| 32 | 18.017 | 1.482 |
| 64 | 16.783 | 1.397 |

Il delta è la differenza assoluta media rispetto alla cattura precedente nella **stessa serie**, non un errore rispetto al ground truth. [Metriche e percorso delle 12 catture](benchmarks/mandato22_04/denoise_metrics.json), [raw al frame 64](benchmarks/mandato22_04/raw_64.png), [filtrato al frame 64](benchmarks/mandato22_04/temporal_64.png). Il timestamp del pass attivo al frame 64 è circa `0.022 ms` a questa risoluzione: non è un benchmark di gameplay e non dimostra il contributo separato della storia. Non è stato misurato il prima/dopo della sola correzione visiva.

## Traslazione camera e rigetto profondità

Il G-buffer memorizza la distanza lungo il raggio, non la profondità assiale. Con la camera in movimento, confrontare la distanza corrente con la storia significava misurare da due origini diverse. Ora l'hit corrente è confrontato con la sua distanza dall'**occhio precedente**, salvato insieme alla matrice precedente. La soglia relativa resta `max(0.08 * distanza, 0.07 m)`; distanze nulle, non finite o sentinel miss non possono rendere valida la storia. Il test Vulkan `svgf_reprojection_depth_on_vulkan` accetta l'hit corretto sotto traslazione e rigetta un altro hit sullo stesso raggio precedente, scelto proprio perché il vecchio test faceva il contrario. Questo verifica il predicato di profondità, non le percentuali di riuso effettive.

La fixture `--mandato22-04-denoise-motion` ha prodotto [le misure e le catture originali](benchmarks/mandato22_04/motion/denoise_metrics.json) della stessa Cornell Box a **320×180 e 1 SPP**. Entrambi i percorsi eseguono la stessa traslazione/panoramica fino al frame 32, poi un taglio con reset esplicito al frame 33. I due percorsi hanno verificato `frame_index = 0` al taglio. Esempi: [prima del taglio](benchmarks/mandato22_04/motion/temporal_32.png), [al taglio](benchmarks/mandato22_04/motion/temporal_33.png) e [dopo il taglio](benchmarks/mandato22_04/motion/temporal_34.png). I delta RGB tra pose diverse includono variazioni della scena proiettata; non misurano ghosting. Non si dimostra che il renderer rilevi i tagli automaticamente: il reset è esplicito nella fixture. Build Release, check senza default e test workspace incluso il gruppo Vulkan opt-in passati.

## Requisiti aperti

| Sezioni | Stato |
|---|---|
| 10–11 | Audit iniziale e difetto di riproiezione risolto; profilazione dei segnali e delle cause di rumore ancora aperta. |
| 12–14 | Segnali separati, rigetto per ID/roughness/distanza del riflesso, motion vector di oggetti e skinning, e prove spaziale-only ancora aperti. |
| 15–17 | Firefly legittime, limiti FP16, sampling e NRD non validati in questa tranche. |
| 18 | Serie statica e traiettoria camera con taglio esplicito eseguite; servono riferimento ad alto campionamento, oggetti in movimento, metriche di disocclusione, RMSE/PSNR/SSIM e ghosting. |

Riproduzione: `cargo test -p engine_render --release --locked --lib svgf_reprojection -- --ignored --nocapture` e `cargo run -p dragon_graphics_ultimate --release --locked -- --mandato22-04-denoise-motion`. Il prossimo controllo P0 è esporre lunghezza della storia e motivo di rigetto come diagnostiche, poi misurare il movimento di un oggetto e confrontare raw, solo spaziale e temporale separatamente.
