# Evidenze persistenti Mandato 36-E

Directory workstation fuori dal repository: `D:/Storage/RedDragonEngine-Evidence/mandato36e/`. Non ci sono file pesanti o asset privati nei commit.

| File / directory | Evidenza |
|---|---|
| `36d-reference/`, `baseline-1a5fd58.exe`, `baseline/` | Rapporti e log precedenti, binario baseline e repliche a 1/250 personaggi. |
| `captures/rtx-morph/` | Cinque casi RTX, due morph, cambio ring, hit/normal/radiance numerici, PNG e verifica miss dopo despawn. |
| `captures/remy-rtx-balanced-validation/` | 24 frame di Remy/Fast Run a 1080p RTX Balanced con validation attiva; sette BLAS. |
| `captures/remy-rtx-{refit,rebuild}-r*/skin_aa_report.json` | Tre confronti per variante RTX, sotto le stesse condizioni, validation disattivata. |
| `remy-rtx.log`, `remy-rtx-static.log`, `remy-rtx-checkpoint.log`, `remy-rtx-disjoint.log` | Regressione `DEVICE_LOST` con scratch sovrapposto, controllo statico, diagnosi con submit separati, correzione con intervalli disgiunti. |
| `standalone-rtx*.{png,log}` | Caricamento del normale Character Studio nello standalone RTX. |
| `captures/motion-morph/` | 16 casi di motion Raster, dati `.rgba16f`, PNG delle viste e mappe d'errore. |
| `active-slot-bench/`, `final-bench/`, `final-benchmark.csv` | Repliche a 250 e test finale 500 GPU 1080p, prima/dopo payload morph; raw JSON e CSV con wall/percentili, tempi CPU/GPU, memoria e draw. |
| `workspace-final.log`, `renderer-opt-in-final.log`, `dragonvault-external.log`, `assets.json` | Test, validation e confronto SHA-256 dei 15 originali. |

Il [CSV compatto](benchmarks.csv) confronta la baseline locale replicata con le repliche finali Raster. Il [rapporto](../../MANDATO_36E_TECHNICAL_REPORT.md) registra le condizioni e il confronto RTX; il [handoff](../../MANDATO_36E_HANDOFF.md) contiene i comandi.
