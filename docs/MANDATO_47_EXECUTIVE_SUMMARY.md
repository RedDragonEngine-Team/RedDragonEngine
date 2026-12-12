# Sintesi per Marco

Il risultato più solido è il confronto RTX nel soggiorno e nel laboratorio ottico. A parità di cattura e numero di raggi, un unico ciclo per i canali RGB ha ridotto il tempo GPU osservato. Le sonde RTX e le pagine direzionali producono dati consumati dal renderer Vulkan. Entrambe restano sperimentali.

La scena urbana e la griglia fino a 8.192 luci rendono misurabile il sovraccarico locale. Il tetto di 128 contributi aggiuntivi per tile può perdere illuminazione nei punti più densi. La validazione completa dell’editor, il confronto fisico con il path tracer e la copertura di tutti i WS restano aperti. Conservare il branch isolato.

La release finale a 1080p misura 12,745 ms GPU e 60,2 FPS wall nel soggiorno RTX, 8,100 ms e 103,1 FPS nel laboratorio RTX. Il soggiorno raster 4K resta sopra obiettivo a 32,016 ms. La prova di stabilità intermedia ha registrato 25.932 frame senza messaggi di validazione. Galleria in D:\rde-m47-evidence\INDICE_M47.html, copie PNG in TUTTI_GLI_SCREEN.
