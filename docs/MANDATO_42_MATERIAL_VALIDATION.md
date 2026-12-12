# Materiali e superfici

L'errore nel forno bianco cresceva con la rugosità del metallo. La correzione usa la somma A+B della LUT split-sum per la risposta direzionale e miscela le risposte dielettrica e metallica agli estremi. Nel path tracer sono stati corretti il contributo diffuso e la probabilità di campionamento. Il residuo sul metallo ruvido richiede ancora verifica.

| Rugosità | 0 | 0,2 | 0,4 | 0,6 | 0,8 | 1 |
|---|---:|---:|---:|---:|---:|---:|
| Raster iniziale, metallo bianco | 0,9751 | 0,8896 | 0,7798 | 0,6699 | 0,5605 | 0,4524 |
| Raster corretto | 1 | 1 | 1 | 1 | 1 | 1 |
| Cycles | 1 | 1,0018 | 1,0009 | 0,9987 | 1,0003 | 0,9991 |

## Interventi sugli asset

Nel file dragon_graphics_production_showcase.rs, spawn_glb_asset seleziona per nome i materiali importati con RDE_LOOKDEV. Registro nel log finalLook. La finestra usa DefaultLit, opacità 0,14 e trasmissione 0,92. Il tavolino e gli occhi usano ClearCoat, la decorazione metallica anisotropia, i tessuti sheen, il volto Subsurface. La variante stilizzata usa il suo override. I parametri sono proposte artistiche locali, senza scansioni o misure del materiale. La scrittura di un parametro nel materiale non dimostra che ogni lobo sia distinguibile nel frame.

Con l'ambiente docklands la finestra mostra finalmente uno sfondo. Persistono una dominante grigia e una trasmissione poco leggibile. Rimossa una duplicazione del Fresnel nella dispersione. Restano da verificare ordine delle trasparenze, profondità su più strati, assorbimento in funzione dello spessore, anisotropia tangente e microdettaglio al cambio di mip. Nessuna certificazione di equivalenza OpenPBR.
