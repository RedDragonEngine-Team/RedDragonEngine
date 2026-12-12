# M48 · Laboratorio ottico in movimento

600 frame RGBA a 320 × 180. La metrica misura il valore assoluto medio della differenza RGB tra frame consecutivi, in livelli su 255. Per ciascun tratto si esclude il salto iniziale.

| Primo frame | Condizione | P50 | P95 | Massimo |
|---|---|---|---|---|
| 0 | Statica | 0.031 | 0.033 | 0.035 |
| 60 | Traslazione | 0.110 | 0.115 | 0.122 |
| 240 | Oscillazione e comando solare | 0.921 | 1.247 | 1.302 |
| 360 | Cambio FOV | 0.557 | 0.590 | 0.793 |
| 480 | Esposizione dimezzata | 0.051 | 0.204 | 0.590 |
| 540 | Ripristino | 0.031 | 0.034 | 0.039 |

L’intervallo statico finale torna vicino a quello iniziale. Il MAD non distingue una scia dal movimento reale e non misura il salto al cambio di camera. Restano da validare porte e personaggi animati. Dati in pi_signal_motion/frame_sequences.

Fonte locale in D:/rde-m48-evidence. Build renderer 9dee405, RTX 3060.
