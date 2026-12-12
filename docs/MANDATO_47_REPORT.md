# Mandato 47 · RedDragonEngine

**Checkpoint parziale** del 12 dicembre 2026 su feature/mandato-47-unified-light-transport. Base 77d87de, worktree D:\RedDragonEngine-M42. Le misure provengono dalla RTX 3060 locale. Le prove intermedie identificano la modifica in esame e non certificano la build finale.

## Risultati verificati

| Modifica | Riscontro | Evidenza in D:\rde-m47-evidence |
|---|---|---|
| Profiling atlante per frame in flight | 60 aggiornamenti nella scena 13, 60 riusi nella 17 | atlas |
| Dispersione RGB in un unico ciclo | stesse immagini e raggi, P50 GPU inferiore in entrambe le scene | rtx_before, rtx_compact |
| GI RTX Ultra a campionamento alternato | 256 sonde, 64 aggiornate a regime, due rimbalzi e momenti di distanza | progressive, compact_ctrl |
| Pagine direzionali | 4 aggiornate su 36 nella scena dinamica, 0 su 36 nella statica | vsm, fixed |
| Illuminazione a tile | 7.987 luci attive su 8.192 nel test 19 | cluster8192 |
| Nuova strada urbana | 7.900 luci attive su 8.192, 3.034 tile oltre budget | city8192 |
| SVGF | residuo compensato durante la variazione FOV da 0,938 a 0,874 | temporal_a, temporal_c |

## Interpretazione

Il confronto ottico isolato in debug con validazione e carico concorrente ha dato 19,060 → 12,571 ms nel soggiorno e 15,628 → 8,149 ms nel laboratorio. Per ciascuna coppia coincidono gli hash SHA-256 dei PNG e i conteggi finali dei raggi. La sola selezione adattiva precedente aveva ridotto i raggi senza un beneficio temporale dimostrato. Il cambiamento decisivo osservato è la riduzione dei siti di chiamata nello shader.

I file GPU_BENCHMARKS, CPU_PROFILING, PASS_TIMINGS e VRAM_REPORT distinguono le campagne per nome. I risultati grezzi, inclusi tentativi non validi, sono su D:. Vedere FINAL_TECHNOLOGY_MATRIX, REMAINING_LIMITATIONS e HANDOFF per il perimetro residuo. Nessuna certificazione production-ready.

## Misure conclusive in release

Build del codice ff27bc0. Sessioni consecutive dopo il soak, con validazione disattivata e 60 campioni dopo il riscaldamento. Le modalità RTX usano lo stesso profilo e differiscono per RDE_FULL_DISPERSION. I raggi sono quelli dell’ultimo frame misurato.

| Campagna | Scena | GPU P50 ms | P95 | P99 | Wall FPS | Raggi |
|---|---|---:|---:|---:|---:|---:|
| final_raster | 01_modern_living_room | 9.989 | 10.496 | 10.519 | 67.1 | 0 |
| final_raster | 03_fsb_operator_studio | 4.895 | 5.375 | 5.405 | 165.2 | 0 |
| final_raster | 02_cozy_stone_house | 10.350 | 10.490 | 10.626 | 77.9 | 0 |
| final_raster | 13_active_shadows_pcss | 3.786 | 4.339 | 4.347 | 194.7 | 0 |
| final_raster | 17_omnidirectional_point_shadows | 5.008 | 5.290 | 5.299 | 153.5 | 0 |
| final_raster | 19_clustered_1024_lights_stress | 9.288 | 9.733 | 9.777 | 83.8 | 0 |
| final_raster | 20_optical_glass_caustics_lab | 5.447 | 5.726 | 5.747 | 148.3 | 0 |
| final_raster | 21_urban_night_street | 10.730 | 11.088 | 11.109 | 68.4 | 0 |
| final_rt | 01_modern_living_room | 12.745 | 12.885 | 12.951 | 60.2 | 6785078 |
| final_rt | 20_optical_glass_caustics_lab | 8.100 | 8.658 | 8.996 | 103.1 | 8395671 |
| final_full | 01_modern_living_room | 12.748 | 13.154 | 13.599 | 57.8 | 6785078 |
| final_full | 20_optical_glass_caustics_lab | 8.389 | 8.911 | 9.016 | 98.5 | 8449625 |
| final_4k | 01_modern_living_room | 32.016 | 32.894 | 33.147 | 25.5 | 0 |

La campagna final_raster usa RDE_LIGHT_COUNT=1024, compresa la nuova scena urbana. final_4k usa RDE_WIDTH=3840. La campagna di stabilità ha completato 1.800,024 secondi e 25.932 frame con contatori [0,0,0] sulla build intermedia 0e783c7.

## Dove trovare le immagini

Aprire D:\rde-m47-evidence\INDICE_M47.html. Le immagini originali sono nelle sottocartelle screenshots delle singole campagne. I file results.json contengono le distribuzioni campionate. Le directory temporal_a, temporal_b e temporal_c contengono 600 frame RGBA ciascuna in frame_sequences. Per i risultati dei test consultare workspace_final.log. Per la stabilità vedere soak/soak.jsonl e hardware.csv.

Le 83 copie PNG sono in D:\rde-m47-evidence\TUTTI_GLI_SCREEN. Il prefisso identifica la campagna. screenshots_sha256.csv associa ciascuna copia al suo originale. L’archivio include le prove iniziali con errori, segnalate nella galleria.

## Scostamenti da approfondire

Il soggiorno raster 4K ha richiesto 32,016 ms contro 29,928 ms riportati da M46. Il target di 25 ms resta aperto. A 1080p il pass trasparenze e particelle ha richiesto 3,177 ms. La scena 19 mostra la differenza maggiore rispetto alla baseline, con 44,69% dei pixel oltre 8 livelli in almeno un canale. Il budget per tile, l’ordine dei contributi e la ripetibilità della scena richiedono un’analisi dedicata prima di dichiarare parità visiva.
