# M48 Â· Errori del composito HDR

Il riferimento comune Ã¨ il PT aggiornato a 1.024 SPP. Le colonne di bias sono percentuali. RMSE Ã¨ calcolato sulle triple RGB lineari, SSIM sulla luminanza mappata per il display.

| Scena | Prima | Dopo | R | G | B | RMSE | MAPE % | Croma | SSIM |
|---|---|---|---|---|---|---|---|---|---|
| 10_cornell_offscreen_gi | -51.520 | -33.801 | -38.463 | -33.072 | -22.002 | 0.618 | 52.470 | 0.094 | 0.772 |
| 11_two_rooms_door_closed | -57.373 | -39.190 | -45.027 | -39.008 | -31.734 | 0.030 | 39.260 | 0.163 | 0.808 |
| 25_emissive_calibration | -46.848 | -45.392 | -45.676 | -45.310 | -42.553 | 0.132 | 90.196 | 0.395 | 0.281 |
| 26_ref_window_room | -26.595 | -26.661 | -27.953 | -26.284 | -12.186 | 0.217 | 86.802 | 0.536 | 0.217 |
| 27_ref_area_light_room | -75.163 | -67.912 | -69.815 | -67.614 | -59.920 | 6.109 | 70.790 | 0.061 | 0.497 |
| 28_ref_metal_roughness_sweep | -58.490 | -47.161 | -49.314 | -46.888 | -39.551 | 6.235 | 49.097 | 0.104 | 0.799 |
| 29_ref_analytic_floor | -25.939 | 1.205 | 1.175 | 1.205 | 1.293 | 0.102 | 1.267 | 0.001 | 0.998 |

Solo il piano rientra nel 10% complessivo. La finestra peggiora lievemente. Gli errori medi nascondono distribuzioni spaziali molto diverse. Per le code P50, P95 e P99 consultare pi_metrics.json, per la griglia 3 Ã— 3 i comparison.json di pi_after.

Fonte locale in D:/rde-m48-evidence. Build renderer 9dee405, RTX 3060.

