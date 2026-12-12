# M48 · Living Room a 1080p

Tre processi indipendenti per percorso, High nativo. Per ogni prova si scartano altri 64 campioni dei 256 salvati. FPS da tempo medio, 1% low dal tempo medio dei due frame più lenti. Percentili wall-clock in ms. La mediana GPU include i 256 campioni.

| Prova | N | FPS | P50 | P95 | P99 | 1% low | GPU P50 |
|---|---|---|---|---|---|---|---|
| pi_raster_0 | 192 | 72.937 | 13.544 | 14.561 | 15.811 | 58.542 | 9.435 |
| pi_raster_1 | 192 | 79.275 | 12.518 | 13.294 | 13.884 | 71.892 | 8.398 |
| pi_raster_2 | 192 | 72.539 | 13.619 | 14.655 | 14.813 | 67.057 | 9.488 |
| pi_rtx_0 | 192 | 34.656 | 28.636 | 31.832 | 32.569 | 30.434 | 23.279 |
| pi_rtx_1 | 192 | 34.455 | 28.787 | 31.527 | 34.245 | 27.909 | 23.498 |
| pi_rtx_2 | 192 | 34.827 | 28.323 | 31.841 | 34.022 | 29.182 | 23.244 |
| pi_living_di_0 | 192 | 32.988 | 30.024 | 33.393 | 35.031 | 28.195 | 24.631 |
| pi_living_di_1 | 192 | 32.995 | 30.114 | 32.974 | 33.735 | 28.786 | 24.841 |
| pi_living_di_2 | 192 | 32.923 | 30.352 | 32.987 | 33.815 | 28.231 | 24.641 |

Il raster conserva 1.638 draw call. RTX standard scarta sette luci aggiuntive, living_di le carica tutte tramite ReSTIR. Nessuno dei due percorsi RTX raggiunge 60 FPS. Non è stato impiegato frame generation. Origine nei results.json delle prove indicate.

Fonte locale in D:/rde-m48-evidence. Build renderer 9dee405, RTX 3060.
