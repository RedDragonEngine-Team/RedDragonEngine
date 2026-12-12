# Ricostruzione temporale · WS28

Tre sequenze RTX della scena 20, 600 frame ciascuna a 960×540. A è il controllo, B usa quattro tap ovunque, C li usa soltanto sopra soglia. L’analisi confronta i frame 12–59 e 552–599 con il precedente. Per pan, luce in movimento e FOV usa coppie ogni sei frame, tasselli 16×16 e ricerca della traslazione a passi di 4, 2 e 1 pixel su campioni diversi da quelli usati per la misura.

| Intervallo | A | B | C |
|---|---:|---:|---:|
| Statico | 0,03238 | 0,03422 | 0,03238 |
| Pan | 0,14378 | 0,15187 | 0,14378 |
| Moto e sole | 0,86143 | 0,86143 | 0,86143 |
| FOV | 0,93777 | 0,86640 | 0,87433 |

La misura è un residuo, non una stima assoluta del ghosting. Il block matching non distingue disocclusioni e variazioni fisiche. A è release, B e C debug. Le sequenze precedono la cache progressiva. Riproduzione con tools/mandato47_temporal.py e le directory temporal_a temporal_b temporal_c.
