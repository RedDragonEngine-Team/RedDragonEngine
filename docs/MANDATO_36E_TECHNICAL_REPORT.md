# Mandato 36-E — Geometria dinamica Raster/RTX

Checkpoint parziale su `mandato-36e` da `1a5fd58`. Test hardware su RTX 5060 Ti 16 GB, driver 621.47, Vulkan 1.4.357, Khronos 1.4.363. Nessun push. Tutti i 15 SHA-256 degli asset locali coincidono con 36-D. Log, PNG, sequenze, risultati grezzi e binario baseline sono conservati in `D:/Storage/RedDragonEngine-Evidence/mandato36e/`, fuori da Git e dalla directory Temp.

## WS01–WS02 — Pose condivise e accelerazione RTX

Raster e RTX usano lo **stesso buffer corrente di vertex skinning GPU**. Quando il percorso RTX sperimentale è attivo, il comando del renderer RTX registra la deformazione e la rende disponibile alla lettura del vertex stream, al gather e alla build AS. La build o il refit `ALLOW_UPDATE` usa BDA del buffer corrente con stride `Vertex`; l'arena `MeshTriGpu` riceve posizione e normale dallo stesso stream. UV e colori restano quelli immutabili della mesh. GLB non skinnati e percorso RTX statico mantengono BLAS compatte. Gli indici RTX sono una copia pulita `u32` persistente per mesh; il buffer index Raster non è condiviso.

Il test usa aree scratch disgiunte e allineate alla capability del dispositivo per BLAS e TLAS. Prima di questa correzione Remy falliva con `ERROR_DEVICE_LOST`; la stessa scena in statico funzionava. Separare temporaneamente i submit diagnostici aveva isolato la dipendenza. Il percorso corretto non richiede i submit diagnostici. Il TLAS viene aggiornato per la sola variazione della posa; una nuova topologia porta il normale sync scena a ricostruirlo. Una BLAS dinamica non referenziata viene rilasciata dopo il ritiro del TLAS precedente. Il percorso serializzato RTX preesistente rimane tale.

- **Verifica numerica live:** cinque frame, due morph contemporanei, tre joint, moto entità/scheletro e passaggi 2→3→2 slot. Riferimento: intersezione CPU del triangolo deformato, normale interpolata e colori baricentrici. Errore massimo per componente: hit **`4,768e-7 m`**, normale **`1,353e-5`**, colore lineare **`1,073e-4`**. Il despawn produce un miss. Core e sync validation: 0 errori, 0 warning nel run numerico.
- **Remy live:** 24 acquisizioni consecutive RTX Balanced 1920×1080 con sette BLAS dinamiche e 0 errori Khronos/sync. In standalone con il normale progetto Character Studio: sette refit e nessun errore/warning Vulkan. Lo screenshot a pieno frame rende visibile la posa animata e la sua ombra. Non sono state isolate verifiche numeriche di riflessi/GI fuori frustum; il path tracer CPU non consuma questi buffer.
- **Opt-in:** `RDE_RTX_DYNAMIC_GEOMETRY=1`, su hardware ray query, senza automatismo di produzione. In standalone `RDE_RUNTIME_RTX=1` seleziona Hybrid RTX Balanced. In editor si usa la modalità Hybrid RTX esistente e F8 mostra build/refit reali. Unsupported skin/morph usa il fallback CPU nel Raster; RTX resta in bind pose per gli input non rappresentati. La history RTX sperimentale è disabilitata finché il suo motion deformato non è collegato.

### Refit vs ricostruzione BLAS

Tre acquisizioni accoppiate per modalità, RTX Balanced a 1080p, stesso Remy/Fast Run, validation **spenta** e primi tre frame esclusi, prima dell'aggiunta del payload morph. `RDE_RTX_FORCE_BLAS_REBUILD=1` forza la sola nuova build BLAS nello stesso percorso; TLAS, posa, shader e camera restano equivalenti. Mediane delle medie dei run: comando GPU deformazione + gather + BLAS/TLAS **0,166 → 0,952 ms** passando dal refit al rebuild; GPU totale RTX **1,395 → 2,203 ms**. Il tempo AS non separa ancora skinning, gather, BLAS e TLAS internamente.

## WS03–WS04 — Morph e motion

Il comando `queue_skin_pose_with_morphs` accetta pesi espliciti in ordine target. Le posizioni e normali si sommano in mesh space prima di LBS; la posa precedente conserva i propri pesi. Fino a quattro target GPU FP32, con fallback CPU per stream non rappresentabili. Il packed stream pesi conserva 20 byte per vertice; per ciascun morph ci sono 24 byte per vertice una tantum (delta posizione+normale). I quattro pesi per posa aggiungono 16 byte a ogni palette. I test usano fixture sintetiche perché la libreria locale inventariata non contiene morph.

Le posizioni/normali morfate arrivano davvero al Raster e al ray query RTX, non a un buffer diagnostico scollegato. Non sono implementati morph tangente/handedness, più set skin, attraversamento di 256 joint, facial animation o collegamento automatico ai track morph glTF/controlli editor.

Il readback del motion attachment Raster ha passato **16 casi**: agli 11 di 36-D si aggiungono morph, GPU→CPU, CPU→GPU e pacing 2→3→2. Il caso morph verifica 6.545 pixel interni (errore NDC massimo **`3,035e-5`**); un cambio di backend rifiuta la history del modello invece di proiettarla usando la posa di un altro stream. Sono ancora aperti camera-only numerico indipendente nel resolve, LOD, resize fisico, pose sharing e motion RTX deformato.

## WS05–WS06 — Scalabilità e memoria

Il ring logico ha tre slot massimi, ma ogni mesh alloca i soli slot attivi; le risorse in eccesso vengono rilasciate dopo `device_wait_idle` nel cambio esplicito di pacing. Se l'espansione fallisce, gli slot parzialmente aggiunti vengono rimossi e resta attivo il ring precedente. Lo storico posizioni è ancora allocato per ogni slot attivo; suballocation/rest sharing e budget adattivo non sono chiusi.

Baseline 36-E riprodotta su binario `1a5fd58`: **76,11 FPS**, p95 **14,231 ms**, `1.116.126.000` byte e `2.145,9 MiB` device-local con 250 personaggi. Tre ripetizioni finali a pari qualità, 1080p Raster TAA, 48 frame di warm-up e 180 misurati: mediana **73,20 FPS**, p95 **14,723 ms**, `779.961.000` byte (**0,726 GiB, −30,1%**) e `1.715,5 MiB` device-local. I pesi morph aggiungono `112.000` byte di palette rispetto al packing con due slot misurato prima di WS03. Il ridimensionamento raggiunge il target dei buffer compute; non viene attribuito un incremento FPS.

Prova finale full quality 500 istanze, nessun LOD o pose sharing: 3.500 mesh GPU, **36,56 FPS**, p95 **29,232 ms**, `1.559.922.000` byte compute e `2.935,7 MiB` device-local. Non è una vertical slice di gioco.

## Stato

Validazione del checkpoint finale: **744** test workspace passati (0 falliti, 26 ignorati), **26** renderer opt-in passati separatamente con Khronos e sync validation e **13** test DragonVault passati fuori dal workspace. Standalone finale: **sette refit**, 0 errori e 0 warning Vulkan. I log dei tentativi `DEVICE_LOST` sono preservati separatamente dai run corretti.

| WS | Stato | Evidenza o limite |
|---|---|---|
| 00 | `VERIFIED_LIVE` | Base, benchmark, log test, capture e baseline replicati fuori Temp. |
| 01 | `PARTIAL` | Vertex stream GPU condiviso Raster/RTX opt-in; indici separati, tangenti e bounds Raster dinamici aperti. |
| 02 | `PARTIAL` | Build/refit/shading verificati nel renderer live e nello standalone. Restano riflessi/ombre fuori camera, path tracing, budget e verifica estesa su altre GPU. |
| 03 | `PARTIAL` | Morph position/normal e history verificati; tangenti, import dei track, 8 pesi e rig oltre 256 non chiusi. |
| 04 | `PARTIAL` | 16 casi numerici, cambio backend/pacing; camera-only del resolve, LOD, resize fisico e motion RTX aperti. |
| 05 | `NOT_IMPLEMENTED` | Nessuna nuova Animation LOD o pose sharing. |
| 06 | `PARTIAL` | Target buffer raggiunto su workload misurato; pool/suballocation e history selettiva ancora aperti. |
| 07 | `NOT_IMPLEMENTED` | Character Studio esistente verificato in standalone, ma non è il Combat/Crowd Sandbox. |
| 08 | `PARTIAL` | Telemetria reale F8 collegata; manca editor completo di morph, pool, pose cache e frame stepping. |
| 09 | `PARTIAL` | Tre repliche principali, 500 full quality, verifiche Vulkan e test. Non eseguiti soak di 30 minuti o GPU-assisted; 1.000 e matrice 1440p/4K ancora aperti. |
| 10 | `PARTIAL` | Criteri complessivi non soddisfatti. |
| 11 | `PARTIAL` | Checkpoint, file tecnici e riproduzione; follow-up nel handoff. |

[Handoff e comandi](MANDATO_36E_HANDOFF.md) · [Evidenze persistenti](benchmarks/mandato36e/README.md)
