# M48 Â· StabilitÃ  del riferimento

Le due stime usano semi diversi. La variazione Ã¨ la media a 1.024 SPP meno la media a 4.096 SPP, divisa per la seconda. RMSE relativo usa la luminanza media a 4.096 SPP. Il confronto RTX conserva lo stesso frame.

| Scena | Delta PT % | RMSE relativo | Bias RTX % | Diretta % | Indiretta % |
|---|---|---|---|---|---|
| 10_cornell_offscreen_gi | -0.055 | 0.033 | -33.837 | -6.463 | -67.011 |
| 11_two_rooms_door_closed | -0.011 | 0.054 | -39.196 | 0.078 | -62.945 |
| 25_emissive_calibration | -0.040 | 0.130 | -45.414 | -85.371 | -86.680 |
| 26_ref_window_room | 0.164 | 0.056 | -26.540 | -90.445 | -87.879 |
| 27_ref_area_light_room | 0.023 | 0.022 | -67.905 | -51.535 | -93.669 |
| 28_ref_metal_roughness_sweep | 0.925 | 0.395 | -46.672 | -40.029 | -88.635 |

Le medie variano meno dellâ€™1%. La struttura locale dello sweep metallico resta rumorosa. Il piano non ha richiesto la seconda campagna. Le stime non sono intervalli di confidenza. Dati in pi_extended.json e pi_extended/reference.

Fonte locale in D:/rde-m48-evidence. Build renderer 9dee405, RTX 3060.

