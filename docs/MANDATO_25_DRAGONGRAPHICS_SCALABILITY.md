# Mandato 25 — Scalabilità di DragonGraphics

## Baseline e misure sulla Intel Iris Xe

Il riferimento è il commit `4739c80`. Nel [dossier del Mandato 24](MANDATO_24_DRAGONGRAPHICS_PRODUCTION_RENDERING.md) il confronto alternato finale aveva dato 178,28 FPS medi, 47,25 FPS nei 1% low e 11,26 ms al P99 nello showcase Raster a 960 × 540. A Palermo La Noce il tempo GPU era di 59–67 ms. Le due scene richiedono misure indipendenti.

Il profiler dell'editor permette di attivare i timestamp delle fasi Raster e ordina gli intervalli per durata. Il renderer legge i dati dello slot dopo la fence già usata per riutilizzare i buffer. La lettura non richiede il flag Vulkan `WAIT`. La raccolta dettagliata è disattivata per default. Per acquisirla nello showcase si imposta `RDE_PROFILE_GPU_PASSES=1`.

Nel caricamento reale di Palermo, `CityStreamingManager::stream_around` seleziona fino a 16 tile, legge in modo sincrono i JSON vicini e li passa insieme a `import_urban_lidar_tiles_at`. L'editor registra una mesh per il terreno, una per i tetti, una per le strade, una per i dettagli architettonici e gruppi di edifici per materiale. Il culling della scena e delle ombre usa il volume dell'istanza. I triangoli fuori camera che appartengono a un gruppo parzialmente visibile possono quindi arrivare alla GPU. L'entità dello spreco richiede misure con partizionamento spaziale a parità di triangoli sorgente.

Il pass ombre riusa le tessere valide. Per ogni tessera invalidata, percorre gli elementi della scena, verifica il volume contro il frustum della luce e registra una draw indicizzata per ogni caster ammesso al LOD più dettagliato. Questo spiega come 254 aggiornamenti di tessera abbiano prodotto 111.506 draw nel Mandato 24, circa 439 per aggiornamento.

### Prima cattura GPU

Showcase Palermo, Iris Xe, piano energetico Bilanciato, 960 × 540, 180 frame di warm-up e 2.000 campioni. Durate medie misurate tra timestamp consecutivi sul command buffer grafico.

| Intervallo | Tempo GPU medio |
|---|---:|
| Preparazione e culling | 0,020 ms |
| Atlante ombre | 0,018 ms |
| Avvio del render pass principale e cielo | 0,160 ms |
| Geometria della scena | 4,367 ms |
| Particelle | < 0,001 ms |
| Frame GPU complessivo | 4,564 ms |

La geometria occupa circa il 96% del tempo GPU in questa cattura. L'intervallo include il lavoro degli shader di superficie. Distinguere il costo dei triangoli da quello dello shading richiede ulteriori prove. Gli intervalli con poco lavoro includono l'overhead delle marcature.

La cattura conserva i tempi cronologici dei frame, i campioni GPU, la versione del driver, le risoluzioni, la modalità di presentazione, i frame in volo, l'hash del binario e la durata del processo. [Dati grezzi della cattura](benchmarks/mandato25/showcase-profile.json)

### Confronto della strumentazione disattivata

Cinque coppie alternate sullo stesso percorso, con un nuovo processo per esecuzione e 2.000 frame misurati dopo il warm-up. Mediane per binario.

| Misura | Baseline Mandato 24 | Diagnostica Mandato 25 disattivata |
|---|---:|---:|
| FPS medi | 180,40 | 179,97 |
| FPS nei 1% low | 35,08 | 44,63 |
| P99 | 11,86 ms | 10,80 ms |
| GPU media | 4,566 ms | 4,579 ms |

Il tempo GPU medio è vicino tra le due serie. Questo confronto precede le ottimizzazioni geometriche. Le mediane del candidato restano fuori dai tre obiettivi iniziali. [Baseline](benchmarks/mandato25/before.json) · [Candidato](benchmarks/mandato25/after.json)

### Baseline Palermo La Noce

Il commit locale `b8a8d6c` introduce la diagnostica. Il flight recorder della build Release ha acquisito i timestamp dal progetto reale sul portatile. È stata eseguita una cattura per modalità.

| Modalità | Frame | GPU media | Ombre | Geometria | Triangoli medi della scena |
|---|---:|---:|---:|---:|---:|
| Editor idle | 81 | 59,95 ms | 40,77 ms | 18,77 ms | 2.658.720 |
| Camera in movimento | 82 | 61,91 ms | 40,63 ms | 20,89 ms | 2.478.026 |
| Play In Editor | 68 | 71,33 ms | 38,90 ms | 31,62 ms | 2.496.059 |

Le ombre occupano il 68% del frame GPU in idle. Il numero di triangoli della tabella si riferisce ai disegni di scena e non comprende le ripetizioni per luce. [Cattura idle](benchmarks/mandato25/palermo-before/idle.json) · [Camera](benchmarks/mandato25/palermo-before/camera.json) · [Play In Editor](benchmarks/mandato25/palermo-before/pie.json) · [Immagine](benchmarks/mandato25/palermo-before/pie.png)

### Culling dei triangoli nelle ombre su Palermo

Cinque coppie di esecuzioni Release su Iris Xe, per un totale di 30 catture. Ogni valore è la mediana delle cinque esecuzioni nella stessa modalità. Gli FPS di ogni esecuzione derivano dal tempo medio di frame.

| Modalità | FPS prima → dopo | P99 frame (ms) | GPU (ms) | Ombre (ms) | Geometria (ms) |
|---|---:|---:|---:|---:|---:|
| Editor idle | 14,46 → 27,81 | 155,72 → 104,29 | 62,08 → 31,62 | 41,88 → 10,54 | 19,83 → 20,70 |
| Camera in movimento | 14,54 → 27,92 | 155,99 → 72,81 | 64,68 → 33,67 | 43,05 → 11,17 | 21,42 → 22,25 |
| Play In Editor | 13,52 → 27,10 | 94,98 → 45,55 | 69,99 → 36,40 | 43,17 → 11,19 | 24,91 → 24,41 |

Il commit `a12a12d` suddivide le mesh statiche grandi in gruppi di 512 triangoli e scarta i gruppi esterni al frustum di ciascuna luce. In PIE il tempo delle ombre è sceso del 74%. La geometria visibile resta il pass più costoso. In idle il contatore di scena passa da 2.658.727 a 2.658.301 triangoli con 48 draw call in entrambe le versioni. Il picco mediano del working set del processo passa da 1.026 a 1.028 MiB. Il rilevatore registra il picco sull'intera esecuzione. Il target di 30 FPS resta aperto in tutte e tre le modalità. [Dati delle cinque coppie](benchmarks/mandato25/palermo-clusters/comparison.json) · [PIE prima](benchmarks/mandato25/palermo-clusters/before-pie.png) · [PIE dopo](benchmarks/mandato25/palermo-clusters/after-pie.png)

### Strade, edifici e personaggi del progetto reale

Il distretto importato contiene 2.200 edifici. L'ispezione delle mesh genera conteggi per materiale e per cella degli atlanti. Nel campione iniziale le 199 insegne usano tutte le 20 celle, le 43 saracinesche e le 156 vetrine coprono quattro varianti ciascuna e i 489 ingressi coprono tutti gli otto modelli. Il tetto in coppi conta 5.587 triangoli, la copertura in lamiera 447, gli attraversamenti 276, il basalto stradale 20 e le persiane di legno 4.224. I conteggi descrivono il distretto caricato, prima del culling della camera.

Per Remy il progetto assegna materiali separati a pelle, occhi, ciglia, capelli, maglia, pantaloni e scarpe. Le UV e i pesi delle sette mesh skinned rimangono quelli del rig. Le maschere di capelli e ciglia usano il ritaglio alfa nel materiale. Normal attenuate e rugosità diverse distinguono la pelle, il tessuto e la cornea. La stampa della maglia occupa le due isole UV del torace. [Edifici](benchmarks/palermo-anime/edifici.jpg) · [Strade](benchmarks/palermo-anime/strade.jpg) · [Insegne](benchmarks/palermo-anime/insegne.jpg)

### Streaming e stabilità temporale

Su cinque cambi di zona da 300 m il tempo mediano del tick più lungo per cambio è passato da 979,60 ms sincroni a 0,188 ms con preparazione in background. La latenza mediana fino alle mesh pronte è passata da 979,60 a 692,86 ms. La prova misura CPU e parsing con altre compilazioni attive. Il tempo di installazione delle collisioni e di upload GPU richiede una misura nel gioco. [Misure del percorso](benchmarks/mandato25/urban-streaming.json)

Il resolve temporale su Iris Xe ha completato le prove con Validation Layers e verifica della sincronizzazione. L'HUD mantiene gli stessi pixel nei modi Native, FXAA e TAA. Al frame 7 l'errore assoluto medio della scena contro il riferimento supersampled è 1,76 in Native, 3,21 in FXAA e 3,77 in TAA. Native rimane il valore predefinito. [Sequenza, reference e misure](benchmarks/mandato25/temporal/README.md)

### Verifiche di compilazione e pipeline

Il riferimento del Mandato 23 (`aed92b8`) conserva le immagini e le sequenze Raster e il primo benchmark riproducibile. `daa22a2` introduce il riuso delle tessere d'ombra e le misure di frame pacing. `61b8feb` ripristina le luci autoriali e i valori predefiniti di progetto nella preparazione Raster/RTX. Il confronto di La Noce usa quelle impostazioni, come documentano le catture del flight recorder.

Il modulo renderer ha superato 76 test unitari. È stata poi eseguita la suite esplicita di sei test numerici sul dispositivo Intel Iris Xe. Tutti sono passati, compresi distribuzione GGX, normal map e rigetto della storia SVGF per profondità, movimento e superficie. Il test di compilazione del render graph e di aliasing delle risorse transitorie appartiene alla suite del renderer. [Log dei test numerici](benchmarks/mandato25/vulkan-numeric.txt)

La prova prolungata ha completato 20 giri e 100 cambi di zona su 1.000 tile indicizzate. A ogni ritorno nello stesso punto coincidono le quantità di tile, edifici, strade e triangoli. In Debug con compilazioni concorrenti, la mediana fino alle mesh pronte è 1.963,85 ms e il tick più lungo è 55,77 ms. Il programma ha prodotto il percorso completo. Il primo campionatore Windows ha perso il codice di uscita del processo e la serie della memoria. I dati dei 100 cambi descrivono quindi la ripetibilità geometrica. [Percorso ripetuto](benchmarks/mandato25/streaming-20-laps.json)

La build Release `94DD315C…B11A` ha catturato dieci viste di La Noce prima e dopo l'installazione di PalermoAnime. Il confronto statico mostra le portefinestre allineate ai balconi, i materiali stradali, i fronti commerciali e la stampa sulla maglia di Remy. Il primo piano mostra ancora pelle e capelli troppo chiari e bordi irregolari sulle maschere. [Edifici prima e dopo](benchmarks/palermo-anime/confronto-edifici.jpg) · [Strade prima e dopo](benchmarks/palermo-anime/confronto-strade.jpg) · [Remy prima e dopo](benchmarks/palermo-anime/confronto-protagonista.jpg)

La prima prova PIE con i nuovi materiali ha riprodotto due volte un arresto su `f32::clamp` con limiti NaN. Le mesh senza vertici mantengono un AABB sentinella con limiti infiniti. Il commit `c662e41` esclude questi AABB e le trasformazioni con estremi non finiti prima di creare ostacoli del personaggio. I cinque test del modulo collisioni sono passati, compreso il caso della mesh vuota. La riprova sulla Release aggiornata è in corso.

### Verifica Release del pacchetto standalone

L'ispezione del pacchetto Shipping di La Noce ha verificato 106 entità persistenti, 62 alias di mesh cotte e 47 materiali PalermoAnime assegnati a mesh attive, compresi tutti e sette i materiali di Remy. Le 141 mappe usate nel pacchetto corrispondono byte per byte agli originali. È una verifica del contenuto esportato. La prova in esecuzione e il cambio di zona standalone richiedono le rispettive acquisizioni. [Controllo dei contenuti](benchmarks/palermo-anime/standalone/report.json)

### Matrice geometrica Release su Intel Iris Xe

Tutte le 21 combinazioni sono state eseguite a 960 × 540 con 120 frame misurati per caso. Il tempo GPU medio è espresso in millisecondi.

| Triangoli di input | Aggregati | Mesh separate | Istanze |
|---:|---:|---:|---:|
| 10.000 | 2,62 | 2,84 | 1,76 |
| 100.000 | 2,98 | 2,97 | 3,22 |
| 500.000 | 5,66 | 5,63 | 9,41 |
| 1.000.000 | 11,59 | 7,81 | 11,39 |
| 2.500.000 | 13,01 | 13,83 | 14,33 |
| 5.000.000 | 21,52 | 26,36 | 13,72 |
| 10.000.000 | 40,43 | 46,92 | 19,29 |

A 10 milioni di triangoli in input, il renderer ne invia in media 6,54 milioni con la mesh aggregata e 7,40 milioni con mesh separate o istanze. Le istanze usano una sola draw call e in questa serie hanno il tempo GPU più basso per i due carichi maggiori. La configurazione più veloce varia ai carichi intermedi. I dati derivano da una sola esecuzione per caso e parte delle misure coincide con compilazioni ed esportazione in background. I valori di FPS e frame pacing sono osservazioni di questa sessione. [Riepilogo e dati per ciascun caso](benchmarks/mandato25/geometry/summary.json)

A 10 milioni di triangoli, il contatore delle allocazioni GPU gestite dal renderer riporta picchi di 345,39 MiB per la mesh aggregata, 288,17 MiB per le mesh separate e 2,88 MiB per le istanze. È il contatore delle risorse tracciate dal renderer nella fixture. Il working set campionato è 403,53 MiB nel caso istanziato. Il campionatore non ha raccolto il working set negli altri due casi, quindi la RAM di processo non è confrontabile su questa serie. La raccolta ora inizia subito dopo il lancio, mentre la ricerca della finestra avanza senza attese nella stessa iterazione. [Riepilogo](benchmarks/mandato25/geometry/summary.json)

### Risoluzione interna e nuova prova Play In Editor

Nello showcase Palermo Street con uscita a 1280 × 720, la mediana delle tre prove Release passa da 10,20 ms GPU alla risoluzione nativa a 7,33 ms GPU con ricostruzione spaziale da 960 × 540. Le righe opache dell'HUD coincidono pixel per pixel. La prova Vulkan su Intel Iris Xe verifica anche le transizioni della risoluzione adattiva. L'ordine fisso dei casi e la variabilità tra esecuzioni limitano il confronto fra gli algoritmi AA. [Metodo, Validation Layers e dati](benchmarks/mandato25/resolution/README.md)

La nuova build Release con la correzione degli AABB ha completato la cattura Play In Editor sulla scena La Noce e salvato immagini e profiler. La cattura registra 45,51 ms medi a frame, circa 22 FPS, e 81,67 draw call medie. Gli scope CPU inclusivi riportano 19,86 ms per il renderer, 19,37 ms per la simulazione, 2,85 ms per il layout egui e 1,71 ms per la tassellazione UI. Il profilo descrive la scena con i nuovi materiali, quindi include differenze di contenuto rispetto alla serie dedicata al culling delle ombre.

La prova PIE ha spostato Remy di 12,1 cm sul piano orizzontale con KeyW e ha acquisito la stessa inquadratura di Bar Luna nelle varianti diurna e notturna. Le dieci viste distinte sono state acquisite con l?editor sullo stesso monitor di Visual Studio Code, DISPLAY2.

La seconda prova dei 100 cambi di zona ha terminato con codice 0 e 544 campioni di memoria raccolti in circa 145 secondi. Il working set ha raggiunto 196,10 MiB e la memoria privata 252,63 MiB. La mediana dei campioni dal 21º al 240º è 119,92 MiB di working set e 147,78 MiB di memoria privata. Negli ultimi 240 campioni le mediane sono 124,04 e 148,12 MiB. La prova misura il processo Debug che prepara le mesh mentre erano in corso compilazioni. L’allocazione GPU e la memoria dell’editor richiedono misure a parte. [Memoria](benchmarks/mandato25/stream-memory/memory.json) · [Percorso](benchmarks/mandato25/stream-memory/route.json)

### Piazza Noce dai riferimenti fotografici

La scena locale collega le finiture originali di PalermoAnime ai sette layer della piazza. L’ispezione dell’importatore ha trovato geometria in ogni gruppo. L’intonaco giallo oliva conta 32 triangoli di facciata, le tende 144 e le tapparelle 432. L’isola con lastre chiare conta 20 triangoli, l’asfalto rilevato 102, l’inserto in cubetti 112 e la colonna votiva 1.500. Il perimetro dell’isola, le aiuole e l’albero seguono i dati del rilievo disponibili. La colonna è una ricostruzione dalle fotografie. [Rilievo dei layer](benchmarks/palermo-anime/piazza-noce-coverage.json) · [Inquadrature](benchmarks/palermo-anime/piazza-noce-inquadrature.md)

Il primo export Shipping aveva raggiunto il rendering con zero triangoli. Il test di regressione Release successivo ha verificato il roundtrip delle mesh vuote sia nel formato cotto sia nel fallback precedente. Il risultato del test riguarda il decoder. La conferma in gioco dipende dal secondo pacchetto.

La verifica `cargo clippy --workspace --all-targets --offline --locked` è terminata con successo e avvisi. Sono state corrette le costanti approssimate che interrompevano la verifica nel navmesh e nell'editor dei socket. `cargo fmt --all -- --check` continua a segnalare differenze di formattazione diffuse già presenti, tra cui `engine_ai/src/agent_tools.rs`. La suite Release completa era stata sospesa per dare precedenza alla build di gioco e richiede una nuova esecuzione.

### Percorsi di visibilità e sincronizzazione ancora da completare

Il percorso Vulkan GPU-driven prepara oggetti, selezione LOD e comandi di disegno indiretti quando è abilitato e supportato. Le mesh statiche grandi usano il partizionamento CPU in gruppi per le draw dirette e per ogni luce d'ombra. La classe `HiZDepthPyramid` esiste come implementazione CPU, ma nel pass Vulkan le dimensioni Hi-Z sono impostate a zero. La fixture delle meshlet costruisce e verifica cluster, ma il frame Raster corrente non usa mesh shader. Occlusion culling Hi-Z operativo e visualizzazione dei volumi rimangono attività aperte.

Nel caricamento texture al primo uso, i nuovi descriptor non richiedono `device_wait_idle`. Le sostituzioni di descriptor già utilizzati e i percorsi legacy di texture attendono ancora il device prima della modifica. Gli upload asincroni delle mesh usano lo staging ring esistente. La preparazione JSON e geometria dei distretti è in background, mentre installazione mesh e ricostruzione delle collisioni si eseguono sul thread principale. Le misure di streaming CPU non includono il costo GPU né quello di installazione collider.
