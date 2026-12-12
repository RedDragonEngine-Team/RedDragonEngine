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
