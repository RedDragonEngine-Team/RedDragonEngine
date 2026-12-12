# M48 Â· Segnale prima e dopo il filtro

Misura istantanea a 320 Ã— 180 dopo 256 frame. Lâ€™ultima colonna confronta lâ€™immagine filtrata con la prima esecuzione standard della stessa scena. Il prefisso m47_prod deriva dal nome storico dei file.

| Prova | Grezzo | Filtrato | Delta % | RMSE rispetto allo standard |
|---|---|---|---|---|
| normal_10_cornell_offscreen_gi.hdr | 1.128 | 1.052 | -6.787 | 0.000 |
| normal_11_two_rooms_door_closed.hdr | 0.035 | 0.032 | -10.101 | 0.000 |
| normal_20_optical_glass_caustics_lab.hdr | 4.186 | 4.151 | -0.830 | 0.000 |
| repeat_10_cornell_offscreen_gi.hdr | 1.126 | 1.052 | -6.635 | 0.029 |
| repeat_11_two_rooms_door_closed.hdr | 0.035 | 0.032 | -8.874 | 0.006 |
| repeat_20_optical_glass_caustics_lab.hdr | 4.178 | 4.151 | -0.642 | 0.046 |
| no_probes_10_cornell_offscreen_gi.hdr | 0.942 | 0.867 | -7.893 | 0.324 |
| no_probes_11_two_rooms_door_closed.hdr | 0.025 | 0.023 | -6.543 | 0.015 |
| no_probes_20_optical_glass_caustics_lab.hdr | 4.005 | 3.982 | -0.583 | 0.266 |
| ultra_10_cornell_offscreen_gi.hdr | 1.129 | 1.051 | -6.919 | 0.029 |
| ultra_11_two_rooms_door_closed.hdr | 0.035 | 0.031 | -11.699 | 0.005 |
| ultra_20_optical_glass_caustics_lab.hdr | 4.187 | 4.152 | -0.834 | 0.045 |
| motion_20_optical_glass_caustics_lab.hdr | 4.195 | 4.162 | -0.792 | 0.070 |

Il secondo processo non riproduce bit per bit il primo. La differenza negativa osservata nelle due stanze richiede medie temporali e verifica del clamping prima di escludere una perdita sistematica. Fonte pi_signals.json.

Fonte locale in D:/rde-m48-evidence. Build renderer 9dee405, RTX 3060.

