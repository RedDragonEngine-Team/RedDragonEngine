# Qualità temporale | Due sequenze reali

Soggiorno a 1920 × 1080. Le cartelle sequence/frame_sequences e stable/frame_sequences contengono ciascuna 600 frame RGBA non compressi e i metadati. I file temporal.json e temporal2.json riportano ogni misura. La simulazione procede a passi di 1/60 s. Il readback comporta un costo aggiuntivo e non misura il frame rate interattivo.

## Origine e correzione

La matrice di riproiezione includeva lo spostamento dei campioni TAA anche a camera ferma. Il commit df3c687 conserva la proiezione stabile per la storia della camera e quella con jitter per il raster. A camera identica la trasformazione della storia è l'identità. La profondità della camera viene presa al centro del pixel. La maschera reattiva riduce il peso della storia al crescere della velocità. Le tre modifiche sono state provate insieme.

Luma in valori di codice 0–255 con pesi 0,2126 / 0,7152 / 0,0722 su griglia di passo tre in entrambe le direzioni. Per ogni frame si calcolano differenza assoluta media dal precedente, percentile 99 e quota di campioni con variazione oltre otto livelli. La tabella usa le medie fra frame.

| Intervallo incluso | MAD | p99 | Oltre 8 |
|---|---:|---:|---:|
| Fermo 12–59 iniziale | 1,722 | 26,57 | 4,56% |
| Fermo 12–59 corretto | 0,710 | 10,52 | 1,45% |
| Traslazione lenta 60–239 | 2,331 | 40,04 | 6,18% |
| Movimento rapido e sole variabile 240–359 | 45,220 | 141,28 | 67,97% |
| Cambio FOV 361–479 | 2,656 | 43,42 | 6,75% |
| Esposizione dimezzata 492–539 | 0,702 | 10,48 | 1,48% |
| Ripristino 552–599 | 0,710 | 10,52 | 1,45% |

La riduzione della MAD statica è del 58,8%. Il valore medio di luma è passato da 157,49 a 158,40. Nei due run il flag di storia si disattiva ai frame 480 e 540. Lo spostamento brusco al frame 360 mantiene la storia. Questo caso richiede una verifica delle scie. Le variazioni in movimento includono il contenuto che cambia posizione. Mancano compensazione del moto in analisi, ground truth, una sequenza con personaggio animato e una misura degli errori di disocclusione. Il residuo su tende e contorni resta visibile.

Ripetere con python tools/mandato42/temporal.py e il percorso della singola cartella di acquisizione. Servono NumPy e Pillow.
