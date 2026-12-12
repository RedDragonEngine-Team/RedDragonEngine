# M48 Â· Attese e registrazione dei comandi

Mediane in millisecondi delle attese sullâ€™acquisizione, sulla fence e sulla presentazione. Gli ultimi due percentili riguardano solo la presentazione. Stesso campione di 192 frame delle misure Living Room.

| Prova | Acquire | Fence | Present | Present P95 | Present P99 | Draw |
|---|---|---|---|---|---|---|
| pi_raster_0 | 0.002 | 0.005 | 10.309 | 10.586 | 10.769 | 1638 |
| pi_raster_1 | 0.002 | 0.006 | 9.276 | 9.602 | 9.689 | 1638 |
| pi_raster_2 | 0.002 | 0.006 | 10.378 | 10.634 | 10.711 | 1638 |
| pi_rtx_0 | 0.002 | 0.008 | 1.224 | 1.752 | 1.924 | 0 |
| pi_rtx_1 | 0.002 | 0.008 | 1.225 | 1.621 | 1.977 | 0 |
| pi_rtx_2 | 0.002 | 0.007 | 1.148 | 1.737 | 2.006 | 0 |
| pi_living_di_0 | 0.002 | 0.007 | 1.169 | 1.734 | 2.127 | 0 |
| pi_living_di_1 | 0.002 | 0.007 | 1.189 | 1.706 | 1.980 | 0 |
| pi_living_di_2 | 0.003 | 0.009 | 1.283 | 1.696 | 1.863 | 0 |

Nel raster la presentazione assorbe la quota maggiore dellâ€™attesa osservata. Il tempo puÃ² sovrapporsi allâ€™esecuzione GPU, quindi non va sommato al tempo GPU. In RTX prevale il costo dei raggi. I contatori a zero del percorso compute non dimostrano assenza di lavoro. Mancano la registrazione CPU isolata e una prova multi-draw indirect.

Fonte locale in D:/rde-m48-evidence. Build renderer 9dee405, RTX 3060.

