# Ambiente · WS30–31

Nel fragment shader il ramo con ambiente usa env_sh_irradiance e env_specular. Altrimenti combina il cielo analitico con le sonde a sei assi. Il ramo RTX usa eval_physical_sky per le direzioni senza impatto. La scena urbana imposta una luce solare debole e un cielo scuro.

Non sono stati verificati nuovi confronti HDRI, campionamento per importanza della mappa, ciclo giorno e notte o calibrazione fotometrica. La scena urbana usa parametri artistici e non costituisce un riferimento in lux.
