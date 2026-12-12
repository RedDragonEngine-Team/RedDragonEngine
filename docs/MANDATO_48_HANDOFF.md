# Mandato 48 ? Consegna del branch m48-def

**Stato parziale. Nessuna promozione in produzione.** I dati provengono dalla RTX 3060. Il renderer misurato ? 9dee405, l?editor separato ? c114475. La build dell?editor non modifica l?eseguibile di misura. Il branch ? stato pubblicato su origin/m48-def senza merge in main.

## Che cosa cambia

| Commit | Intervento |
|---|---|
| 4c0306b, 33c3837, 2d4e080 | Checkpoint A, B, C gi? pubblicati nella storia di origin/main |
| cf77d25 | Scene e AOV HDR, stime emissive, allineamento del diffuso diretto RTX con il PT |
| 82969be | Rifiuto di normali opposte in SVGF e reset della storia sui cambi repentini di FOV |
| bd4ed81 | Filtro SSR con pesi rinormalizzati sul bordo visibile |
| a7a935e | Rimozione della seconda attenuazione da AO e intensit? del cielo nel diffuso tracciato |
| 9dee405 | Irradianza ?L sulle sonde, invalidazione locale allo spegnimento, indici hash delle luci |
| c114475 | Menu Trasporto luce di Dragon Graphics Studio, preset e salvataggio locale |
| 32e60f5 | Procedure riproducibili, misure e limiti |

## Risultati

Sul piano con luce puntiforme legacy il bias diretto passa da ?26,75% a +0,00028% e quello totale da ?25,94% a +1,21%. Questo verifica una configurazione specifica. La [Cornell Box](MANDATO_48_HDR_METRICS.md) passa da ?51,52% a ?33,80% sul totale. Il deficit indiretto rimane del 66,99%. La scena finestra peggiora di circa 0,06 punti percentuali. Nelle zone non emissive sono visibili rumore e ombre troppo scure. Le [stime a 4.096 SPP](MANDATO_48_PT_CONVERGENCE.md) confermano l?ordine di grandezza del deficit. Lo sweep metallico conserva rumore locale elevato.

Le anteprime seguenti sono a 64 ? 36, con identica camera per coppia. La colonna PT usa 4.096 SPP salvo il piano a 1.024. La mappa relativa usa sempre 1.024 SPP. Blu indica luce mancante e rosso eccesso. La baseline include il lavoro locale gi? presente su M48-C. Il dettaglio storico e le immagini a piena risoluzione restano nella galleria locale D:/rde-m48-evidence/M48.html.

| Scena | Prima | Dopo | PT | Errore |
|---|---|---|---|---|
| 10_cornell_offscreen_gi | ![prima](benchmarks/mandato48/10_prima.png) | ![dopo](benchmarks/mandato48/10_dopo.png) | ![PT](benchmarks/mandato48/10_PT.png) | ![errore](benchmarks/mandato48/10_errore.png) |
| 11_two_rooms_door_closed | ![prima](benchmarks/mandato48/11_prima.png) | ![dopo](benchmarks/mandato48/11_dopo.png) | ![PT](benchmarks/mandato48/11_PT.png) | ![errore](benchmarks/mandato48/11_errore.png) |
| 25_emissive_calibration | ![prima](benchmarks/mandato48/25_prima.png) | ![dopo](benchmarks/mandato48/25_dopo.png) | ![PT](benchmarks/mandato48/25_PT.png) | ![errore](benchmarks/mandato48/25_errore.png) |
| 26_ref_window_room | ![prima](benchmarks/mandato48/26_prima.png) | ![dopo](benchmarks/mandato48/26_dopo.png) | ![PT](benchmarks/mandato48/26_PT.png) | ![errore](benchmarks/mandato48/26_errore.png) |
| 27_ref_area_light_room | ![prima](benchmarks/mandato48/27_prima.png) | ![dopo](benchmarks/mandato48/27_dopo.png) | ![PT](benchmarks/mandato48/27_PT.png) | ![errore](benchmarks/mandato48/27_errore.png) |
| 28_ref_metal_roughness_sweep | ![prima](benchmarks/mandato48/28_prima.png) | ![dopo](benchmarks/mandato48/28_dopo.png) | ![PT](benchmarks/mandato48/28_PT.png) | ![errore](benchmarks/mandato48/28_errore.png) |
| 29_ref_analytic_floor | ![prima](benchmarks/mandato48/29_prima.png) | ![dopo](benchmarks/mandato48/29_dopo.png) | ![PT](benchmarks/mandato48/29_PT.png) | ![errore](benchmarks/mandato48/29_errore.png) |

## Prestazioni e controlli

Il [Living Room nativo](MANDATO_48_LIVING_ROOM.md) a 1080p mantiene 1.638 draw call raster. Mediane di tre processi con 192 frame utili ciascuno, 72,94 FPS raster e 34,66 FPS RTX standard. La seconda misura esclude sette luci di coda. Con tutte e sette caricate da ReSTIR DI si misurano 32,99 FPS. Il raster 4K richiede 30,45 ms GPU. I target rimangono aperti. Il confronto storico fra stress uniformi a 16.384 luci passa da 4,58 a 53,09 FPS con lunghezze di acquisizione differenti. Non ? una misura isolata dell?ottimizzazione CPU. [8.192 luci non certificate, 16.384 sperimentali](MANDATO_48_LIGHT_SCALING.md).

[Verifiche](MANDATO_48_VALIDATION.md) con 818 test workspace superati e altri 31 test del renderer eseguiti separatamente. Sei prove Vulkan con Validation Layers a 720p hanno restituito contatori nulli. Il [filtro temporale](MANDATO_48_DENOISER_METRICS.md) mostra scarti da approfondire. Nessun determinismo bit per bit. La prova di stabilit? di 120 minuti ? in corso al momento della prima pubblicazione. Non viene attribuito alcun esito anticipato.

## Integrazione e rischi

[Pass registrati](MANDATO_48_RENDERGRAPH.md), [sonde](MANDATO_48_PROBE_TELEMETRY.md), [ombre e riflessi](MANDATO_48_SHADOW_REFLECTION_REPORT.md) e [controlli Studio](MANDATO_48_STUDIO.md) riportano i limiti delle verifiche. La correzione della normalizzazione modifica la luminosit? degli interni. La perdita di confidenza delle sonde dopo lo spegnimento pu? essere visibile durante il ripopolamento. Verificare anche la reazione dei materiali misti e il costo dei nuovi calcoli.

Restano da completare integrazione XeSS nel motore RTX persistente, prerequisiti NRD, denoising dedicato DI e separazione dei segnali, moto skinned, controlli interattivi, confronti per tutte le 14 scene e le modalit?, misure di leaking e White Furnace pi? stringenti, prove dinamiche di ombre e riflessi, multi-draw e tempi delle trasparenze. La raccolta comprende 30 documenti M48. La direttiva integrativa non elenca i 30 nomi originali, quindi la corrispondenza puntuale non ? verificata.

[Misure JSON e anteprime](benchmarks/mandato48) ? [Script](../tools/m48) ? [Audit Git](MANDATO_48_GIT_AUDIT.md) ? [Trasporto radiometrico](MANDATO_48_ENERGY_TRANSPORT.md)
