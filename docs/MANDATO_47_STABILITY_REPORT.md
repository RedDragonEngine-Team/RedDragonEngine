# Stabilità della build 0e783c7

La prova RDE_SOAK_SECONDS=1800 ha registrato 25932 frame in 1799.96 s fino all’ultimo campione. Il ciclo varia camera, sole, scala interna, profili e SSR. RTX effettivo in 6072 frame. La modalità RTX del profilo non implica dispatch RTX nel soggiorno.

| Scena | Frame |
|---|---:|
| 03_fsb_operator_studio | 10356 |
| 07_anime_cinematic_stylized | 8047 |
| 01_modern_living_room | 7529 |

Distribuzione dei contatori Vulkan per frame {(0, 0, 0): 25932}.

| Misura | Primo | Ultimo | Picco |
|---|---:|---:|---:|
| GPU °C | 44 | 50 | 57 |
| VRAM intera GPU MiB | 1335 | 3966 | 5523 |
| Working set processo MiB | 20.4 | 551.6 | 1163.0 |
| Memoria locale tracciata MiB | 123.6 | 463.4 | 463.4 |

Utilizzo GPU medio 32.9%, massimo 94%. CPU del processo 330.3 secondi cumulativi. Il monitor campiona ogni 10 secondi e il primo campione precede il caricamento. Mediana GPU delle finestre iniziale e finale 21.07 e 20.41 ms su circa 900 frame per finestra. P99 wall di render_frame 102.38 ms esclusa la pausa del limitatore.

Build intermedia con sonde RTX iniziali. Le prove e le compilazioni concorrenti alterano i tempi e la VRAM globale. Il ciclo cambia scene e profili, quindi la variazione di memoria non basta a dimostrare o escludere un leak. Ripetere sulla build conclusiva con VSM e cache progressiva. Dati in soak/soak.jsonl, hardware.csv, soak.log e soak.err.
