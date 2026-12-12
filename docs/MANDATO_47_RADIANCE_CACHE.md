# Cache di radiance · WS08

La coda del buffer al binding 6 conserva 256 × 6 × 12 = 18.432 byte oltre ai 16 byte di contatori. Due parole contengono RGB e distanza media in half, la terza il secondo momento float. Su scena stabile si aggiorna un quarto della griglia per frame. Il peso della storia arriva a 0,8 e scende se varia la distanza. Cambi di cella della camera, invalidazione temporale, aggiornamenti TLAS o uscita dal percorso stabile forzano la ricostruzione.

In progressive il frame finale aggiorna 64 sonde e conta 8.398.834 raggi complessivi. La cache è limitata al volume locale e non persiste su disco. WorldSpaceRadianceCache in ddgi.rs resta un riferimento CPU separato.
