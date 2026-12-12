# M48 · Sonde e cache nel frame

Snapshot del blocco dragon_gi_telemetry. Le sonde ricollocate possono essere classificate separatamente da quelle attive. Il budget non equivale al numero di sonde convergenti.

| Prova | Residenti | Attive | Ricollocate | Interne | Budget | Pianificate | Cache hit | Cache miss |
|---|---|---|---|---|---|---|---|---|
| pi_rtx_0 | 768 | 374 | 51 | 0 | 96 | 96 | 499760 | 137622 |
| pi_living_di_0 | 768 | 369 | 51 | 0 | 96 | 96 | 497576 | 139806 |
| pi_uniform_8192 | 768 | 563 | 35 | 15 | 96 | 96 | 107319 | 34074 |
| pi_uniform_16384 | 768 | 575 | 33 | 18 | 96 | 96 | 107568 | 33825 |

I contatori dimostrano attività nelle scene campionate. Mancano serie per singola sonda ai frame 1, 16, 64, 256 e 1.024 e misure dei confini fra clipmap.

Fonte locale in D:/rde-m48-evidence. Build renderer 9dee405, RTX 3060.
