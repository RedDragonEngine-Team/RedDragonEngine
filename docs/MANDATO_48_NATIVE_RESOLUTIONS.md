# M48 · Risoluzioni native

Living Room a 1440p e 4K. Una prova esplorativa di 128 frame per configurazione. Il JSON pi_scale.json conserva anche i percentili wall-clock. La risoluzione interna è quella restituita dal renderer.

| Prova | Interna | FPS | GPU P50 ms | GPU P95 ms | GPU P99 ms |
|---|---|---|---|---|---|
| pi_raster_2560 | 2560 × 1440 | 47.438 | 15.832 | 16.224 | 16.334 |
| pi_rtx_2560 | 2560 × 1440 | 21.495 | 40.282 | 40.976 | 41.291 |
| pi_raster_3840 | 3840 × 2160 | 26.433 | 30.451 | 30.966 | 31.250 |
| pi_rtx_3840 | 3840 × 2160 | 10.388 | 89.022 | 94.182 | 95.246 |

Il raster 4K supera 27 ms. Il profilo RTX è quello standard con coda non caricata. Non sono stati verificati equivalenza con XeSS, ripetibilità a queste risoluzioni e tempi separati delle trasparenze.

Fonte locale in D:/rde-m48-evidence. Build renderer 9dee405, RTX 3060.
