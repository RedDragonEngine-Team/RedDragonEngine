# Mandato 37 — DragonGeometry

Checkpoint parziale su `main` da `d73de96`. Il precedente `12fb4af` è contenuto nella storia e il retry soak 36-F (`db2c3a2`) resta interrotto a 13:59. La serie 36 non è chiusa.

## WS00 — Audit

| Sistema esistente | Stato rilevante |
|---|---|
| `scene_cache`, `gpu_driven_pass`, `hiz_pass`, LOD e instancing | Cache scena persistente, selezione GPU di istanze/LOD di mesh, compattazione e draw indicizzati indiretti già live. |
| `mesh_clusters.rs` | Range piatti con bounds CPU nel renderer, baseline per geometria grande. |
| `meshlets.rs` | Selettore DAG CPU e kernel WGSL di test; non prova integrazione live o residency. |
| `cooked`, DDC, DragonVault | Formato binario verificato e packaging content-addressed. Il catalogo DragonVault non genera automaticamente pagine DragonGeometry. |
| `urban_stream_worker`, staging ring e memory manager | Worker per distretti, cancellazione e prefetch camera; staging asincrono per upload statici. Non sono page residency. |
| RenderGraph e materiale | Il normale `render_frame` mantiene shader PBR, shadow pass, TAA e binding esistenti. |
| Compute skinning e RTX | Serie 36: input skin condivisi opt-in, fallback esplicito, BLAS/TLAS già operative. Nessuna modifica al kernel dello skinning per questo checkpoint. |

Tre coppie a 250 Remy, stesso binario 36-F, 1080p: riuso disattivato/attivato **58,31/76,65 FPS** e mediana del pass compute **6,844/3,419 ms**. È una conferma del delta dovuto al riuso sullo stesso binario.

Altre tre repliche alternate, senza riuso: **5,208 ms** compute per 36-E (`d553eb8`), **5,189 ms** per il binario 36-F intermedio con normali affini (`timings-soak.exe`), **6,845 ms** per `0422792`, che gestisce anche il secondo set. Il confronto fra checkpoint colloca la regressione dopo l'introduzione delle normali affini, ma non è da solo un A/B del secondo set. In `0422792` lo stesso stream immutabile viene riletto per la posa corrente e quella precedente, anche con quattro influenze. Il riuso sorgente fra mesh rimane opt-in; l'inversa trasposta delle normali e il suo segno non vanno rimossi per recuperare il costo.

A/B su tre coppie a 250, con la sola modifica del kernel e cache condivisa spenta: la lettura unica dei pesi per vertice, riutilizzata dalla posa corrente e precedente, porta il tempo compute mediano **6,884 → 5,145 ms** e gli FPS mediani **67,76 → 76,00**. L'eventuale secondo set resta condizionale e la matematica delle normali affini non cambia. Passano di nuovo i 26 test opt-in, il probe RTX dinamico (incluse le influenze secondarie) e i 20 casi motion Raster; callback live `0/0/0`. Non è stato necessario separare i kernel in pipeline distinte per recuperare questo workload.

## WS01 — Inventario

`Asset 2`: 54 file, 1.898.808.479 byte, 11 GLB, 3 glTF, 1 FBX e file di supporto. SHA-256 invariati dopo l'inventario esteso. Il report include accessori, copertura degli attributi, alpha, materiali, dimensione, bounds nello spazio delle primitive e triangoli istanziati dalla scena glTF predefinita. La classe di densità usa le soglie 10k, 100k e 1M triangoli sorgente. Non sono ancora qualificati topologia non-manifold, componenti, degenerazioni e attributi FBX su tutta la libreria.

## WS02–WS15 — Stato della pipeline

| Workstream | Stato | Limite |
|---|---|---|
| 02–03 | `PARTIAL` | Import reale, ordine spaziale lossless, gerarchia AABB esatta; normal cone, connettività e proxy gerarchici aperti. |
| 04 | `NOT_IMPLEMENTED` | Non ci sono approssimazioni del cut; le LOD tradizionali restano LOD intere. |
| 05 | `NOT_IMPLEMENTED` | Il cut DragonGeometry è CPU. Il pass GPU-driven preesistente non è una prova di selezione gerarchica. |
| 06 | `PARTIAL` | `.emesh` v2 con indici paginati, checksum BLAKE3, LZ4 e accesso selettivo. Il vertex stream resta unico. |
| 07–08 | `NOT_IMPLEMENTED` | Mancano cache/residency a pagina, budget, richieste GPU e fallback residente. |
| 09 | `PARTIAL` | Draw indicizzati verificati live nello standalone, senza mesh shader. Restano da verificare editor/PIE e gli altri profili. |
| 10 | `PARTIAL` | Fallback tradizionale RTX Balanced verificato live sul castello; niente residency/LOD delle BLAS. |
| 11–12 | `PARTIAL` | Scene statiche; streaming per distretto preesistente. Cooker evita geometrie dinamiche, alpha mask e blend. |
| 13 | `INTEGRATED_UNVERIFIED` | Controllo del preset reale nello Static Mesh Editor; qualifica interattiva/PIE aperta. |
| 14–15 | `PARTIAL` | Scene standalone generate dal CLI; non sono quattro progetti authorati, né prove temporali complete. |
| 16–20 | `PARTIAL` | Repliche WS00, 12 catture Raster comparative e stress istanziato live; mancano campagne a regime, budget simulati, GPU-assisted e soak del 37. |

## Catture e misure

Il cooker ha prodotto quattro pacchetti caricabili nel runtime normale. I numeri sono separati per **unici dopo import / istanziati / sottomessi nel pass colore**, senza confonderli con la visibilità a livello di pixel:

| Contenuto | Unici | Istanziati | Sottomessi |
|---|---:|---:|---:|
| Roccia (foglia 128) | 1.998.414 | 1.998.414 | 1.697.102 |
| Castello | 728.995 | 728.995 | 728.995 |
| Città | 1.344.442 | 1.344.442 | 1.281.594 |
| Interno | 716.035 | 2.433.493 | 1.838.352 |

Sulla roccia, 488 pagine di indici, **72.596.472 byte** di vertici/indici grezzi e **66.014.240 byte** di `.emesh` (−9,1%, incluse le altre sezioni del file). Tre preset: 124.901 / 62.451 / 31.225 nodi; le prove di seek, decompressione e confronto dell'ultima pagina richiedono 0,62–0,79 ms nei run appena cotti. Non sono misure cold-cache o di upload. Import 2,91–2,94 s, ordinamento più costruzione 157–162 ms, serializzazione package 159–167 ms.

### Confronto sulla stessa roccia, stessa camera

Tre avvii per variante, senza validation; è un campionamento della telemetria GPU dello standalone al momento della cattura, non un benchmark FPS a regime.

| Percorso | Draw | Triangoli sottomessi | GPU, mediana snapshot |
|---|---:|---:|---:|
| Legacy: cluster piatti da 512 | 40 | 1.726.542 | 1,84 ms |
| Gerarchia 32 | 178 | 1.681.358 | 1,84 ms |
| Gerarchia 64 | 115 | 1.688.206 | 1,84 ms |
| Gerarchia 128 | 81 | 1.697.102 | 1,84 ms |

Foglie più fini scartano più triangoli, ma aumentano i draw. Il preset 128 toglie l'1,7% di triangoli rispetto al legacy in questa vista e raddoppia circa i draw; nessun guadagno GPU dimostrato. Le PNG con Core/Sync hanno **98,08 dB PSNR**, **0,99999991 SSIM** e **28 pixel RGB diversi** su 1280×720. Questo confronto non misura popping, transizioni o parità di tutta la pipeline temporale.

### Stress istanziato, distinto dalle scene native

64 entità condividono la roccia da **1.998.414 triangoli unici**: **127.898.496 istanziati**, senza 64 copie della mesh. Camera fissa e collisioni escluse. Una coppia di catture con Core/Sync riporta **17.532.912 triangoli sottomessi / 283 draw** nel percorso gerarchico CPU; la telemetria del percorso precedente GPU-driven riportava **127.898.496 / 1 draw** (dall'ultimo slot completato). I tempi GPU della coppia, 5,49 e 33,59 ms, includono la sessione di validation e non costituiscono un benchmark a regime. Le immagini corrispondono a 78,89 dB PSNR e 0,9999913 SSIM. Non si tratta di 128 milioni di triangoli unici, streaming o un test open world con navigazione.

Le quattro catture Raster e la cattura RTX Balanced del castello riportano zero errori Vulkan. L'RTX ha usato il path statico tradizionale; la riga dei draw Raster precedente al compositing non è un conteggio dei triangoli raggiunti in RTX. Workspace: 748 test passati; 26 renderer opt-in passati con Core/Sync; 13 test DragonVault passati da directory esterna. Dopo il cooking i 54 hash sorgente risultano invariati.

Il runtime accetta una durata opzionale nella vista di cattura e registra campioni `SOAK` ogni 30 s durante il normale event loop. Lo smoke test di **2,039 s** ha prodotto il risultato finale, la PNG e contatori `0/0/0`.

**Soak Raster di 30 minuti: `BLOCKED`.** Il run con 64 istanze e camera fissa ha registrato 49 campioni. L'ultimo risale a **1.440,006 s (24 min)**, con **202.798 frame** misurati e contatori Vulkan `0/0/0`. Dopo i primi 30 s la memoria device-local campionata è rimasta a **721,05 MiB** e i campioni GPU a **5,482–5,531 ms**. Il log non mostra `DEVICE_LOST` o errori Core/Sync. Il runtime è uscito dal ciclo eventi senza il marker `finished=true` e senza la PNG finale; il codice di errore si riferisce al file di cattura mancante. La causa dell'uscita non è identificata. Il runtime ora segnala esplicitamente le richieste di chiusura o Escape, e rifiuta i soak interrotti prima di convalidare la PNG. La cattura temporizzata breve continua a passare dopo questa modifica; il tentativo di forzare una chiusura dalla console non ha confermato il percorso di interruzione.

[Handoff e comandi](MANDATO_37_HANDOFF.md) · [Evidenze](benchmarks/mandato37/README.md)
