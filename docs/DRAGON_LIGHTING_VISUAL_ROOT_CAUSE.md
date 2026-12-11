# DragonLighting — Diagnosi della pipeline live

## Baseline congelata (38-A)

`main` a `8625d00` include il risultato del Mandato 37: gerarchia CPU, indici paginati caricati interamente, soak incompleto a 24 minuti. I binari baseline runtime e showcase sono archiviati. L'interno di 37 è stato acquisito in Raster e RTX Balanced con lo stesso package e la stessa camera; il laboratorio nativo ha acquisito corridoio, studio PBR, Cornell box e strada. Le due immagini dell'interno non sono un confronto fra implementazioni dello stesso integratore: ciascun backend ha i propri approssimanti e composizione.

## Anomalie trovate nei percorsi effettivi

| Sintomo o rischio | Connessione accertata nel renderer | Stato della prova |
|---|---|---|
| La scala diretta di una luce RTX amplifica o attenua troppo il risultato | `evaluate_light_component` incorpora `direct_intensity_scale` in `intensity`; `rtx_production.rs` moltiplica una seconda volta per `direct_scale`. Il rapporto lineare 2× diventa 4× a visibilità e risposta materiale costanti. | Da ricatturare con sorgente isolata e stessa esposizione. |
| Luce Raster figliata in posizione diversa da RTX | Raster impacchetta `ent.transform.position/forward()` locali; RTX legge la matrice world. Un faretto figlio può finire vicino all'origine o puntare nella direzione sbagliata. | Riproducibile con luce locale e copia equivalente in world space. |
| Riflessi screen-space privi di input materiale valido | In `live_passes.rs` il binding SSR `normal_rough_tex` riceve la stessa vista del colore scena. L'alpha dei pixel opachi vale normalmente 1 e viene letto come roughness; RGB è interpretato come normale. | Binding comprovato; il pass non può essere qualificato come SSR corretto. |
| Composizione della scena come se fosse un contributo RTX | Tutti e sei gli input campionati del compositor ibrido live sono alias del colore Raster. Poi il resolve fonde il risultato con il beauty a peso fisso. Il backend RTX effettivo è indipendente e compone via output BGRA, non tramite questi alias. | Binding comprovato; il pass non traccia raggi. |
| Scene con particelle potenzialmente più chiare a prescindere dalle particelle | L'input `low_res_vfx_color` dell'upsampler è la vista del beauty, non un buffer separato VFX; il resolve può risommarla. | Binding comprovato, impatto per scena da misurare separatamente. |
| Interno scuro e blu nella baseline Raster | Il package non contiene una calibrazione di luce naturale; il Raster applica irradiance approssimata a cubo, più fattori altezza/normale/materiale. La cattura evidenzia il problema ma non isola quale fattore domina. | Divergenze di AO, irradiance e grading da isolare; nessuna correzione artistica spacciata per fisica. |

Non ci sono prove per affermare che DDGI, ReSTIR-Lite e una Virtual Shadow Map con residency siano responsabili dell'immagine dell'interno. Il percorso effettivo e gli stati sono nel [rapporto](MANDATO_38_TECHNICAL_REPORT.md).

## Conferme prima/dopo (38-B/C)

- Stesso cartoncino grigio, esposizione 1, luce puntiforme fisica e GI/sole a zero: nel Raster il centro passa da **0 a 84** quando la luce figlia usa la posa world. Il riferimento non figliato resta a 84. Le due immagini Raster passano da 149.791 a 10 pixel RGB diversi; RTX aveva già la posizione corretta.
- RTX a guadagni `0,5 / 1 / 2`: **35 / 88 / 152 → 59 / 88 / 120**, valori RGB del pixel centrale a valle di tone mapping. Non sono rapporti lineari di radiance; la correzione lineare si trova nel payload luce, e il valore a 1× è invariato.
- Direzionale con occlusore decentrato: ombre off/on identiche prima; dopo il collegamento di `cast_shadows` cambiano **20.749 pixel** su 640×480. Le catture sono nella pipeline RTX di produzione.
- La correzione del cubo Raster da sola non risolve l'interno scuro. La variante `daylight-art` usa invece una sorgente rettangolare che simula la finestra e un fill caldo, distinta dal confronto tecnico. Legno, pelle e tessuto sono più leggibili; le zone in ombra restano scure, e rimangono artefatti sul soffitto e sui riflessi RTX.
