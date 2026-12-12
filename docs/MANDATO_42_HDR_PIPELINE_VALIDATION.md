# Verifica HDR

## Segnale e punti di misura

Nel percorso Lit con resolve, le varianti HDR di superficie e cielo scrivono colore lineare in RGBA16F. Il pass usa altri quattro target per normale e rugosità, speculare ambientale, risposta speculare e albedo diffusa. I primi due sono FP16, gli ultimi due UNORM a otto bit. Il costo nominale dei cinque colori è 32 byte/pixel, pari a 63,3 MiB a 1080p o 253,1 MiB a 4K. Sono esclusi profondità, storia, allineamenti, descriptor e duplicazioni per frame.

La storia conserva RGB prima della composizione e profondità invertita nel canale alfa. Il resolve legge le impostazioni di scena dal binding 7, applica la composizione e porta l'immagine al display. La cattura EXR copia la scena prima di SSR, ricostruzione e interfaccia. Il PNG legge l'uscita display. Le richieste possono cadere su fasi di jitter diverse.

| EXR soggiorno | Minimo RGB | Massimo RGB | Pixel con almeno un canale > 1 |
|---|---:|---:|---:|
| hdr | 0 | 201,625 | 47,55% |
| matched | 0 | 43,25 | 48,05% |
| stable | 0 | 10,805 | 48,12% |
| finalLook | 0,00262 | 94,625 | 57,44% |

Tutti e quattro i buffer esaminati sono finiti. Massimo e frazioni sono misure per singola acquisizione. La variazione dei picchi richiede un controllo spaziale e temporale del lobo speculare. La chart emissiva documenta separatamente la linearità. Questi risultati non dimostrano l'uscita HDR10, la correttezza dell'intero cielo analitico, l'assenza di doppia trasformazione in tutte le modalità o la parità del backend RTX. Mancano catture dei buffer intermedi dopo ogni effetto e una verifica colorimetrica del monitor.
