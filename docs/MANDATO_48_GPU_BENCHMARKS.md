# M48 Â· Living Room a 1080p

Tre processi indipendenti per percorso, High nativo. Per ogni prova si scartano altri 64 campioni dei 256 salvati. FPS da tempo medio, 1% low dal tempo medio dei due frame piÃ¹ lenti. Percentili wall-clock in ms. La mediana GPU include i 256 campioni.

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

Il raster conserva 1.638 draw call. RTX standard scarta sette luci aggiuntive, living_di le carica tutte tramite ReSTIR. Nessuno dei due percorsi RTX raggiunge 60 FPS. Non Ã¨ stato impiegato frame generation. Origine nei results.json delle prove indicate.

Fonte locale in D:/rde-m48-evidence. Build renderer 9dee405, RTX 3060.


---

# M48 Â· Risoluzioni native

Living Room a 1440p e 4K. Una prova esplorativa di 128 frame per configurazione. Il JSON pi_scale.json conserva anche i percentili wall-clock. La risoluzione interna Ã¨ quella restituita dal renderer.

| Prova | Interna | FPS | GPU P50 ms | GPU P95 ms | GPU P99 ms |
|---|---|---|---|---|---|
| pi_raster_2560 | 2560 Ã— 1440 | 47.438 | 15.832 | 16.224 | 16.334 |
| pi_rtx_2560 | 2560 Ã— 1440 | 21.495 | 40.282 | 40.976 | 41.291 |
| pi_raster_3840 | 3840 Ã— 2160 | 26.433 | 30.451 | 30.966 | 31.250 |
| pi_rtx_3840 | 3840 Ã— 2160 | 10.388 | 89.022 | 94.182 | 95.246 |

Il raster 4K supera 27 ms. Il profilo RTX Ã¨ quello standard con coda non caricata. Non sono stati verificati equivalenza con XeSS, ripetibilitÃ  a queste risoluzioni e tempi separati delle trasparenze.

Fonte locale in D:/rde-m48-evidence. Build renderer 9dee405, RTX 3060.


---

# M48 Â· Carico di luci locali

Scena 19 a 1280 Ã— 720, GI High e ReSTIR DI. Il primo gruppo contiene 64 luci. Le colonne DI e preparazione CPU sono istantanee del frame riportato, non mediane.

| Prova | Coda caricata | Picco per cella | FPS | GPU P50 ms | DI ms | CPU ms |
|---|---|---|---|---|---|---|
| pi_uniform_8192 | 8128 | 1327 | 75.371 | 7.694 | 0.939 | 3.404 |
| pi_concentrated_8192 | 8128 | 8128 | 76.301 | 7.469 | 0.583 | 3.228 |
| pi_uniform_16384 | 16320 | 2644 | 53.091 | 7.921 | 1.335 | 9.720 |
| pi_concentrated_16384 | 16320 | 16320 | 55.330 | 7.490 | 0.869 | 6.990 |

Le scansioni quadratiche del rilevamento luci in DragonGI sono state sostituite da indici hash. Nello storico M48-C uniforme a 16.384 luci risultavano 4,58 FPS su 60 campioni. La prova attuale ha 128 campioni e include altre modifiche. Non isola il guadagno del solo indice. Resta da verificare la copertura fotometrica. 8.192 luci non certificate e 16.384 sperimentali.

Fonte locale in D:/rde-m48-evidence. Build renderer 9dee405, RTX 3060.

