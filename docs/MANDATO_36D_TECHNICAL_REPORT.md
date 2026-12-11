# Mandato 36-D — Checkpoint tecnico

Base `b086006` da `mandato-36c`; baseline precedente `6b113e2`. Branch locale `mandato-36d`. Windows 10.0.19045, Ryzen 9 9900X (12C/24T), 63,56 GiB RAM visibile, RTX 5060 Ti (16.311 MiB), NVIDIA 621.47, Vulkan 1.4.357, Rust 1.100.1; circa 735 GiB liberi su C: e 627 su D: all'audit. Layer Khronos 1.4.363 da SDK LunarG 1.4.363.1 nella directory temporanea 36-C, abilitata solo per le prove. Nessun push e nessun asset privato incluso. I 15 SHA-256 della libreria Michele coincidono con il precedente inventario.

## Motion verificato nel renderer

Il dump `.rgba16f` proviene dallo stesso attachment Raster TAA che il resolve campiona. Il test `--mandato36d-motion` usa mesh a tre joint con variazione di profondità e confronta i campioni interni con proiezione CPU e interpolazione prospetticamente corretta, includendo i jitter Halton di entrambi i frame. **11 casi passati**: fermo, sola camera (attachment oggetti vuoto), traslazione entità, ossa, movimento combinato, posa ferma dopo movimento, teleport, camera cut, despawn, respawn e riduzione risoluzione interna. Errore assoluto massimo NDC **`6,053e-5`** (circa 0,02 pixel a 640 px); nessun errore Vulkan riportato. Il caso combinato include il moto camera; la riproiezione camera-only del resolve non ha un confronto numerico indipendente.

Le discontinuità locali scrivono un flag di rifiuto history; un'entità rientrata non eredita la trasformazione di prima del despawn. Il debugger Raster di Dragon Graphics Studio legge il vero pass: RG codifica moto firmato, blu reattività; la vista rejection mostra accettazione/rifiuto della history. Dump e heatmap sono diagnostici, non attivati nel normale rendering. Morph, LOD switch e resize di swapchain non appartengono alla matrice verificata.

Confronto Remy/Fast Run su 24 coppie di frame TAA GPU, baseline vs 36-D: PSNR RGB medio **67,23 dB**, minimo 63,70; SSIM luma medio **0,999993**, minimo 0,999986. Le metriche coprono l'intero frame, sfondo incluso; supportano l'assenza di differenze macroscopiche dal packing in questo caso, non misurano da sole il ghosting. Entrambe le sequenze hanno girato senza errori di validazione riportati.

Il resolve conserva history e vicinato nella stessa rappresentazione **pre-composite**. Hybrid/SSR/VFX vengono aggiunti al frame corrente dopo il clamp/sharpen del segnale base, evitando che l'overlay entri nella history e venga ricomposto o limitato al massimo RGB del solo vicinato base. Le viste diagnostiche non sostituiscono i dati scritti nella history.

## GPU skinning: memoria e throughput

La GPU usa un indice byte per ciascuno dei quattro joint della palette compatta e pesi FP32. Lo stream precedente contiene `[x,y,z]` FP32, 12 byte; il corrente conserva `Vertex` a 48 byte. Il fallback CPU mantiene il layout precedente. La pipeline motion usa la stride adeguata all'input per draw e mantiene lo stesso shader. Il test compute confronta posizioni correnti, posizioni precedenti e normali con LBS CPU: errore massimo per componente **0 m** sulle posizioni e **`1,192e-7`** sulle normali.

Tre ripetizioni accoppiate, Raster TAA 1920×1080, stesso Remy/Fast Run, 48 warm-up + 180 frame per run. Valori FPS e tempi sono mediane delle statistiche dei tre run; non sono FPS di un gioco. [CSV](benchmarks/mandato36d/skinning-repeats.csv) ed [evidenze raw](benchmarks/mandato36d/README.md).

Workload viewport del laboratorio: richiesta VSync disattivata, present `Auto`, nessun cap software, estensione interna verificata uguale all'output (nessun upscaling). I run archiviati non serializzavano il present mode negoziato; il nuovo JSON di controllo ha registrato `IMMEDIATE`, TAA e target dinamico `0`. PIE e standalone sono stati verificati a parte e non condividono questi numeri FPS.

| Carico GPU | FPS medio prima → dopo | p95 wall prima → dopo | Skin GPU medio prima → dopo | Buffer compute |
|---:|---:|---:|---:|---:|
| 1 | 1.557,46 → 1.575,16 | 0,850 → 0,808 ms | 0,002 → 0,002 ms | 7.039.584 → 4.464.504 byte |
| 250 | 58,68 → 73,97 | 18,161 → 15,231 ms | 8,274 → 5,178 ms | 1.759.896.000 → 1.116.126.000 byte |

Per 250 personaggi: **−36,6%** di byte logici (`1,64 → 1,04 GiB`), GPU frame medio mediano `12,267 → 9,236 ms`, memoria device-local rilevata `2.661,5 → 2.145,9 MiB`. Nessun taglio di vertici o update rate nelle due versioni. La variabilità a una istanza non dimostra un guadagno ripetibile. Auto sceglie il backend dopo 12 frame stabili, con soglie separate (entra GPU a 40.000 vertici, torna CPU sotto 28.000): nel run live un Remy ha usato CPU e dieci Remy hanno usato tutte le 70 mesh compute. È una politica di workload calibrata su questa replica, non Animation LOD o misurazione automatica del break-even per qualsiasi GPU.

| Composizione dei buffer compute a 250 | Prima, byte | Dopo, byte |
|---|---:|---:|
| Vertici correnti (posizione, normale, UV, colore; 3 slot) | 772.524.000 | 772.524.000 |
| Posa precedente (3 slot) | 772.524.000 | 193.131.000 |
| Joint e pesi (una copia per mesh) | 171.672.000 | 107.295.000 |
| Palette corrente e precedente per mesh (3 slot) | 43.176.000 | 43.176.000 |

La tabella non include le geometrie rest/index della cache o le risorse del renderer, né allineamento e frammentazione delle allocazioni Vulkan.

Stress Raster separato a 250 personaggi e 1080p (3600 frame dopo warm-up): **75,43 FPS**, p95 **14,731 ms**, 47,7 s misurati, 1.750 mesh compute e 2.145,9 MiB device-local a fine run. È una prova breve di carico continuativo con validation disattivata; non qualifica un soak prolungato né l'assenza di leak.

## Materiali, RTX e scene

- `scifi_girl_v.01.glb`, prima bloccato da `KHR_materials_pbrSpecularGlossiness`, ora passa il validator: **17 mesh, 326.973 triangoli e 12 materiali convertiti**. I fattori vengono trattati in lineare, RGB delle immagini in sRGB, con alpha e gloss lineari. Le texture generate sono derivate in cache. Sampler con filtri diversi possono usare la stessa mappatura, con approssimazione al campionamento; trasformazioni e domini UV incompatibili vengono rifiutati per l'estensione obbligatoria. L'editor reidrata i materiali dei modelli quando manca un override salvato.
- Ripetuta la verifica bind pose: Striker `121 → 0` segnalazioni conservando prima le matrici originali e poi usando la riparazione in memoria; Kimera zero in entrambi i modi. Nessuno dei due sorgenti è stato modificato.
- Sul modello reale, il confronto RTX Balanced 1080p con la stessa camera mostra la scomparsa del rettangolo scuro del piano `ground` ad alpha zero. I raggi primari ignorano i texel BLEND sotto la soglia Raster; le ombre BLEND leggono alpha della texture/vertice, lasciando il percorso rifrattivo dedicato. Non è un confronto fotorealistico con un path tracer.
- L'RTX Production continua a usare BLAS statiche compatte. Per il refit di geometria animata restano da coordinare il buffer di build BDA e la `MeshTriGpu` di shading, anche per mesh rilevanti fuori frustum, con TLAS/scratch/deferred free. La correzione alpha non modifica questa limitazione.
- `engine-cli stage-model` prepara un progetto normale e una scena standalone a partire da un GLB/glTF statico, con mesh cooked e materiali relativi alla cartella. Scrive solo in una nuova directory. Gli asset originali non vengono modificati né versionati. Le scene sono basi statiche di lavoro; non sono Automotive/Interior completi con camera track, varianti giorno/notte, clear coat dedicato o authoring fisico. Il Character Studio animato di 36-C è ancora disponibile; Combat/Crowd resta un harness, non una vertical slice di gioco completa.

| Progetto locale | Sorgente reale | Triangoli sorgente | Materiali | Runtime |
|---|---|---:|---:|---|
| Automotive | `1983_audi_sport_quattro.glb` | 174.493 | 47 | Raster 720p, 134 draw |
| Interior | `the_great_drawing_room.glb` | 999.999 | 1 | Raster 720p, 625.561 triangoli sottomessi; camera interna |
| SciFi | `scifi_girl_v.01.glb` | 326.973 | 12 | Raster 720p, 17 draw; confronto RTX separato |

Tutte e tre le catture standalone hanno riportato 0 errori e 0 warning Vulkan. Gli stessi tre progetti sono stati aperti nel normale editor e acquisiti con la camera esportata, con 0 errori di validazione riportati. Il secondo run Automotive usa l'inquadratura distante calcolata dalla sfera AABB corretta. Le immagini rimangono locali.

## Validazione

- Workspace seriale: **744 passati, 0 falliti, 26 ignorati**. Opt-in renderer: **26 passati**, eseguiti separatamente con Khronos e sync validation; zero errori rilevati nei log. DragonVault fuori repo: **13 passati**.
- Motion diagnostico, sequenze Remy e confronto RTX 1080p hanno avuto la layer attiva. Le misure di performance accoppiate sono state eseguite senza validation né readback. Soak, GPU-assisted, esaurimento memoria e cambio ripetuto di profilo su altre GPU non sono qualificati.

## Matrice

| WS | Stato | Evidenza o lavoro aperto |
|---|---|---|
| 00 | `VERIFIED_LIVE` | Base verificata; repliche, inventario e riferimento 1.024 SPP recuperati. |
| 01 | `PARTIAL` | Render e tolleranze live verificati su 11 casi; restano camera-only pixel, LOD, morph e resize fisico. |
| 02 | `NOT_IMPLEMENTED` | Diagnosi del percorso; nessun refit dinamico RTX operativo. |
| 03 | `PARTIAL` | Parità FP32 e history posizioni; tangent/morph/8 pesi non integrati. |
| 04 | `PARTIAL` | Riduzione −36,6% `VERIFIED_LIVE`. Pool, aliasing, eviction, frammentazione e budget non chiusi. |
| 05 | `PARTIAL` | Decisione Auto misurata con isteresi; niente LOD/sharing nuovo. |
| 06 | `PARTIAL` | Asset spec/gloss leggibile e renderizzato; preset pelle/occhi/capelli sotto tre regimi non qualificati. |
| 07 | `PARTIAL` | Discontinuità, debug e compositing TAA aggiornati; DLSS, denoising e qualità video estesa non verificati. |
| 08 | `PARTIAL` | Copertura alpha RTX, conversione PBR e compositing; nessuna chiusura di tutta l'illuminazione/streaming. |
| 09 | `PARTIAL` | Workflow 36-C ancora disponibile; retarget editor end-to-end non esteso. |
| 10 | `PARTIAL` | Character 36-C e scene statiche native; mancano vertical slice complete con i requisiti di regia/gioco. |
| 11 | `PARTIAL` | Viste temporali collegate al renderer, stato Auto reale; altri controlli non aggiunti. |
| 12 | `PARTIAL` | Tre repliche accoppiate, risorse e stress 3600 frame; matrice multilivello RTX/4K, 500/1000 e 0,1% low robusti aperti. |
| 13 | `PARTIAL` | Catture lossless e riferimento storico recuperato; manca un nuovo path tracing equivalente su ogni scena. |
| 14 | `PARTIAL` | Suite seriale, opt-in, DragonVault esterno, validazione core/sync; GPU-assisted, soak e fault injection non eseguiti. |
| 15 | `PARTIAL` | Niente feature NVIDIA aggiuntive per Raster, shader FP32 e fallback; test fisici solo su RTX 5060 Ti. |
| 16 | `PARTIAL` | Target buffer e 60 FPS superati sul benchmark a 250; altri requisiti restano aperti. |
| 17 | `PARTIAL` | Checkpoint e handoff pubblicati nel branch locale; non è una chiusura dell'intero mandato. |

[Handoff e comandi](MANDATO_36D_HANDOFF.md) · [Indice evidenze](benchmarks/mandato36d/README.md)
