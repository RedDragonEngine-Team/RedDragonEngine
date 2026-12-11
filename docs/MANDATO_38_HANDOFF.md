# Mandato 38 — Handoff

Branch `main`, base verificata `8625d00`; `feature/gameplay-creation-suite` escluso. Il push incrementale su `main` è autorizzato dopo la baseline. Binari, asset privati ed evidenze restano in `D:/Storage/RedDragonEngine-Evidence/mandato38/`; la libreria sorgente è in sola lettura.

## Checkpoint A

- Acquisite baseline `baseline-calibration/` e `interior-before-{raster,rtx}.png` dai binari archiviati.
- Registrati lo stato parziale di Mandato 37 e le incoerenze di binding e illuminazione in [DRAGON_LIGHTING_VISUAL_ROOT_CAUSE.md](DRAGON_LIGHTING_VISUAL_ROOT_CAUSE.md).
- Prossimo passo: testare le luci isolate nel runtime normale e correggere le cause confermate senza cambiare l'esposizione.

## Checkpoint B–C (parziale)

Il runtime usa trasformazione world per le luci Raster e un solo guadagno diretto RTX. La GI a cubo accumula in lineare, segue la zona inquadrata e usa AABB trasformate; non è DDGI. Il sole esplicito RTX rispetta `cast_shadows`. I tre pass del resolve con alias di beauty non vengono eseguiti: nessuna finta sostituzione per SSR, compositing RTX e upsample particelle. L'IBL, le particelle forward e il backend RTX di produzione restano attivi nei rispettivi percorsi. Il prossimo intervento è isolare la history RTX dopo una variazione di luce, mantenendo disabilitata la history deformata.

## Checkpoint temporale (parziale)

La history RTX statica riparte quando cambia la luce o il budget. Il [probe live](DRAGON_LIGHTING_TEMPORAL_REPORT.md) conserva PNG, dati HDR di una regione 8×8 e indice history. Non abilita la history deformata. Continuità verificata con motion Raster e geometria RTX dinamica della serie 36.

## Riferimento qualità (parziale)

Lo studio 35 è stato riprodotto fino a 1.024 SPP, conservando report di convergenza, heatmap e confronti con Raster e RTX in `path-reference/`. Vedi [rapporto qualità e comando](DRAGON_LIGHTING_QUALITY_REPORT.md).

## SSR e controlli live (parziale)

Il viewport diagnostico SSR usa la guida materiale vera e il depth Raster. Verificare movimento dei raggi e filtro roughness con il comando nel [manuale editor](DRAGON_LIGHTING_EDITOR_GUIDE.md). Nel tab Lighting & GI i controlli scollegati DDGI/ReSTIR/VSM sono stati sostituiti dallo stato reale e da impostazioni GI che aggiornano il renderer.

Il passo successivo per i riflessi in beauty è una guida prodotta insieme a colore HDR e speculare ambientale separato, con sostituzione della sola componente riflettente. Vedi [architettura](DRAGON_LIGHTING_ARCHITECTURE.md).
