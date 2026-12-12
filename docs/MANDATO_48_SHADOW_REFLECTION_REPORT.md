# M48-F · Ombre e riflessi

La composizione raster in raster_resolve.wgsl applica le ombre di contatto alla quota diretta e GTAO a quella ambientale. La sostituzione SSR usa la differenza fra contributo riflesso ed environment moltiplicata per la confidenza. Con confidenza zero il contributo di fallback resta nel colore di partenza. Con confidenza uno viene sostituito. Questo controllo algebrico non dimostra l’assenza di doppio conteggio in ogni percorso.

Il commit bd4ed81 modifica il filtro glossy di reflections.rs. Prima, i campioni oltre il viewport venivano riportati sul bordo e potevano assegnare più volte peso allo stesso texel. Ora vengono scartati prima di textureLoad. Il denominatore comprende soltanto il centro e i campioni accettati. Restano il filtro bilaterale in profondità e il peso di luminanza. Il test di compilazione gerarchica e il compositore CPU sono passati. Le prove GPU dedicate a PCSS/GTAO e VSM sono in pi_gpu.log. L’esecuzione con Validation Layers include Living Room, Cornell e laboratorio ottico.

| Percorso | Stato | Limite della prova |
|---|---|---|
| SSR gerarchico e composizione raster | LIVE_PARTIAL | Mancano sweep controllati di roughness e uscita dallo schermo. |
| Ombre RTX e riflessi da raggi secondari | LIVE_PARTIAL | Distanza massima, clamp HDR e materiale trasmissivo semplificato condizionano il risultato. |
| GTAO e contact shadow | LIVE_PARTIAL | La ripartizione usa quote e non buffer RGB separati. |
| Atlante, PCSS e VSM | LIVE_PARTIAL | I test di singole funzioni non misurano il comportamento sotto pressione sulle pagine. |
| Dual paraboloid e caching | LIVE_PARTIAL | Non ripetuto uno sweep delle giunzioni con occlusori dinamici. |
| Probe, cache e HDRI | LIVE_PARTIAL | In RTX il composito Lit riceve anche un contributo speculare dalle sonde. Parità della vista indiretta e del composito da verificare. |

La scena finestra conserva un forte deficit nelle zone non emissive. La sorgente visibile pesa molto sulla media. Il confronto delle medie globali va letto insieme ai canali e alla griglia regionale in comparison.json.
