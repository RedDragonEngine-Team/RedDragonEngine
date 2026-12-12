# Matrice finale del checkpoint M47

Classificazione prudenziale. Ogni riga rimanda alle schede tecniche M47 con input, consumer, dati o limiti. Nessuna riga ha superato tutti i gate di produzione.

| WS | Sistema | Stato | Evidenza e lavoro residuo |
|---|---|---|---|
| 00–02 | Isolamento, audit e timing | LIVE_PARTIAL | Base, inventario e slot atlante verificati. Audit per tecnologia incompleto. Mancano copertura dei pass e percentili lunghi. |
| 03–04 | Trasporto, fotometria | LIVE_PARTIAL | Composizione HDR e test fisici. Completare parità BSDF e controlli sorgenti. |
| 05 | Cluster | LIVE_INTEGRATED | cluster128–8192, conteggi GPU. Misurare contributi unici e adattare budget. |
| 06–09 | GI e cache | LIVE_PARTIAL | progressive, 64 sonde aggiornate, momenti e rimbalzi. Mancano clipmap, relocation e disocclusioni complesse. |
| 10 | ReSTIR-Lite | GPU_IMPLEMENTED_NOT_CONNECTED | clustered_lighting.rs e test WGSL. Mancano reservoir DI/GI nel frame. |
| 11 | Emissione | LIVE_PARTIAL | city1024 e hit RTX. Campionamento mesh da validare. |
| 12–13 | Atlante e VSM | LIVE_PARTIAL | vsm, fixed. Pagine direzionali reali, richieste CPU. Mancano feedback GPU e pressione sulla memoria. |
| 14–17 | PCSS, RTX, dual paraboloid, GTAO | LIVE_PARTIAL | atlas, ao, hybrid. Mancano calibrazione penombra, sweep angolare e separazione esatta RGB. |
| 18–21 | Riflessi | LIVE_PARTIAL | SSR e fallback radiance RTX. Planari e gerarchia completa non dimostrati. |
| 22–25 | Ottica | LIVE_PARTIAL | rtx_compact, abbe56, legacy. Mancano dispersione uniforme raster e caustiche a flusso validato. |
| 26,28 | Denoising e temporale | LIVE_PARTIAL | tre sequenze da 600 frame. Mancano segnali separati e test di deformazione. |
| 27 | NRD | BLOCKED | SDK locale non trovato. SVGF nativo disponibile. |
| 29 | XeSS | LIVE_INTEGRATED | xess, 1130×636 → 1080p. FSR e DLSS non certificati. |
| 30–36 | Ambiente, volumetria, personaggi, colore | LIVE_PARTIAL | Scene 03, 07 e 21. Mancano sweep HDRI, meteo, materiali specialistici e verifica HDR. |
| 37–38 | Path tracer, confronti | CPU_REFERENCE_ONLY | path_tracer.rs. Confronti M47 tra renderer live, senza ground truth convergente. |
| 39–44 | RTX, budget, Hi-Z, RenderGraph, memoria, CPU | LIVE_PARTIAL | Metriche per pass e firme. Mancano scheduling integrale, residenza e culling hero-mesh certificato. |
| 45–48 | Studio, controlli, diagnostica e preset | LIVE_PARTIAL | Build e sincronizzazione in codice. Restano UX, persistenza e test interattivi. |
| 49–52 | Showcase, città, misure e stabilità | LIVE_PARTIAL | Scena 21 e campagne reali. Estendere matrice risoluzioni e ripetere soak sull’ultimo commit. |
| 53–54 | Chiusura e consegna | LIVE_PARTIAL | Handoff separato, nessun merge. Non approvata la promozione in produzione. |
