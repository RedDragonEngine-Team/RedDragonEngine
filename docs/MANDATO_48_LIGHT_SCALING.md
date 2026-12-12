# M48 · Carico di luci locali

Scena 19 a 1280 × 720, GI High e ReSTIR DI. Il primo gruppo contiene 64 luci. Le colonne DI e preparazione CPU sono istantanee del frame riportato, non mediane.

| Prova | Coda caricata | Picco per cella | FPS | GPU P50 ms | DI ms | CPU ms |
|---|---|---|---|---|---|---|
| pi_uniform_8192 | 8128 | 1327 | 75.371 | 7.694 | 0.939 | 3.404 |
| pi_concentrated_8192 | 8128 | 8128 | 76.301 | 7.469 | 0.583 | 3.228 |
| pi_uniform_16384 | 16320 | 2644 | 53.091 | 7.921 | 1.335 | 9.720 |
| pi_concentrated_16384 | 16320 | 16320 | 55.330 | 7.490 | 0.869 | 6.990 |

Le scansioni quadratiche del rilevamento luci in DragonGI sono state sostituite da indici hash. Nello storico M48-C uniforme a 16.384 luci risultavano 4,58 FPS su 60 campioni. La prova attuale ha 128 campioni e include altre modifiche. Non isola il guadagno del solo indice. Resta da verificare la copertura fotometrica. 8.192 luci non certificate e 16.384 sperimentali.

Fonte locale in D:/rde-m48-evidence. Build renderer 9dee405, RTX 3060.
