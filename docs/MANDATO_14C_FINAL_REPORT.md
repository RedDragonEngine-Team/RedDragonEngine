# Mandato 14C — Architettura incrementale e verifica

Base `347776e`, branch `modifiche-marco`. Le fasi A–G riportano l'analisi del codice, le modifiche, i chiamanti e il livello di verifica raggiunto. Le verifiche parziali identificano il carico effettivamente esercitato.

## A. Revisione indipendente del 14B

| Area | Riscontro in `347776e` |
|---|---|
| UI | `bench-ui → build_tight_ui_primitives → render_frame` era l'unico chiamante del convertitore aggiunto nel 14B. Standalone ed editor/PIE arrivavano a `render_frame` tramite egui. Ogni frame con geometria scriveva i buffer di vertici e indici del proprio slot. |
| Contraddizione sugli upload | Il diagramma confondeva il riuso della cache CPU con il riuso dei buffer Vulkan. Per il caso di 10.000 widget, 79.620 vertici e 119.430 indici occupavano 2.070.120 byte nel formato paint da 20 byte per vertice. Il formato Vulkan da 32 byte implicava 3.025.560 byte di scritture complete per frame, derivati dalle strutture e dai conteggi di quel caso. |
| Lifecycle | Il reset del progetto editor chiamava `clear_scene_and_release_assets`. L'inspector MCP leggeva la snapshot del registry. `reclaim_unreferenced_scene_assets` e la coalescenza dichiarata tramite `begin_in_flight_load` non avevano integrazione nel caricamento produttivo standalone. |
| Audio | `Mutex<Option<cpal::Stream>>` serializzava l'accesso al valore, lasciando possibile spostarlo e distruggerlo su un thread diverso. Il marker della piattaforma in CPAL 0.15.3 esclude sia `Send` sia `Sync`. La sostituzione avviava il nuovo stream prima di ritirare il precedente. |
| Blueprint | Il test concorrente del 14B esercitava il diamond graph. La chiave condivisa era il solo ID del nodo, insufficiente per output multipli e riusi tra letture di stato diverse. |
| Report | L'asserzione sui 500 cicli misurava la RAM del registry in un microbenchmark. L'albero del progetto di gioco contiene soltanto i file `Content/Data/items.json` e `Content/Data/ATTRIBUTION.txt` tracciati. |

## B. Audio e Vulkan

**Audio — analizzato, modificato, integrato, validato su WASAPI nel carico indicato.** `LiveAudioMixer::start → rde-audio-output → CPAL`. Il thread proprietario crea, avvia, sostituisce e distrugge lo stream. I chiamanti condividono stato del mixer, telemetria atomica e una coda di comandi senza accumulo. La chiusura del canale sveglia il proprietario e la distruzione attende il suo join. CPAL WASAPI 0.15.3 inizializza COM per thread e gestisce un thread nativo per il callback. Il backend invia Terminate e attende il callback in corso quando la coda WASAPI è ancora attiva.

Il callback applica `try_lock`, restituisce silenzio in contesa e conserva un contatore di underrun per contesa o budget di durata superato. I callback di errore hanno un contatore dedicato e lo stato del dispositivo osservabile passa a fallback. Il mixer conserva il rate sorgente per voci già partite durante il cambio rate di uscita. Le code di pensionamento trattengono PCM e tag fino al recupero dal lato di controllo. La riapertura richiede un comando esplicito. Restano aperti il recupero automatico, l'estrazione della causa nativa dell'errore, la misura dei dropout end-to-end con loopback e la verifica su backend diversi da WASAPI. [CPAL 0.15.3](https://docs.rs/crate/cpal/0.15.3/source/src/platform/mod.rs) · [Implementazione WASAPI](https://docs.rs/crate/cpal/0.15.3/source/src/host/wasapi/stream.rs)

La suite audio ha passato 12 test. Su Windows sono stati osservati un callback e zero underrun o errori backend in ciascuno di 20 cicli. Ogni ciclo ha sottoposto il mixer a nove riaperture da tre thread con voci silenziose inserite e fermate in concorrenza. Le riaperture hanno usato l'endpoint predefinito.

Il benchmark release offline misura 200 blocchi da 512 frame per carico dopo 20 blocchi di warmup. Con zero voci, la mediana è 36,2 µs e il P99 71,6 µs. Con 64 voci attive e 32 virtuali, la mediana è 256,7 µs e il P99 580,7 µs. Il budget per blocco è 11.610 µs a 44,1 kHz. [Audio JSON](benchmarks/mandato14c_audio.json)

```powershell
$env:RDE_AUDIO_STRESS_CYCLES = '20'
$env:RDE_AUDIO_REQUIRE_CALLBACK = '1'
cargo test -p engine_audio --locked --offline -- --nocapture
```

**Vulkan — analizzato, modificato, integrato, validazione per modalità documentata separatamente.** Le risorse native vengono ritirate dopo la prova di completamento di una submission del graphics queue. Gli upload host di vertici skinnati e uniformi dello slot avvengono dopo la fence. La ricreazione della swapchain azzera gli handle rilasciati e tiene traccia degli oggetti parzialmente costruiti. Il reset della fence avviene al submit e un errore successivo ad acquire interrompe il riuso della stessa istanza del renderer. Il pass principale include le dipendenze dei test depth tardivi. La baseline con il layer Khronos 1.4.370 ha prodotto `VUID-StandaloneSpirv-MemorySemantics-10871`. Naga 28 include la correzione upstream e il nuovo identificativo DDC impedisce il riuso dello SPIR-V obsoleto. [Procedura e precondizioni Vulkan](architecture/VULKAN_VALIDATION.md) · [Correzione Naga](https://github.com/gfx-rs/wgpu/pull/8391)

Lo smoke release di `f578c0f` ha attivato il layer Khronos 1.4.370 su Intel Iris Xe. Core, Synchronization, GPU-assisted e Best Practices hanno concluso cinque scenari ciascuno con zero errori di validazione. Tutti hanno verificato un PNG 1280 × 720 con pixel non uniformi, acquisito durante la proprietà dell'immagine. GPU-assisted ha disattivato i controlli ray tracing e mesh shader per feature mancanti e ha segnalato le modifiche apportate alle feature del dispositivo. La correzione della maschera di accesso ha eliminato l'avviso osservato in Best Practices su `22a23ac`. Un'esecuzione separata di `bench-ui` su `22a23ac` ha verificato l'inserimento del layer Synchronization e non ha prodotto errori del layer. [Validazione Vulkan JSON](benchmarks/mandato14c_vulkan_validation.json)

## C. UI e risorse GPU persistenti

**UI — analizzata, modificata, integrata nei due ingressi del renderer.** `UiLayoutCache → UiPaintCompiler → VulkanRenderer::render_frame_with_paint → pass UI` è il percorso sintetico retained. La revisione della geometria viene confrontata con quella dello slot dopo la fence. Clip e draw metadata vengono letti a ogni frame. `Standalone / Editor / PIE → egui → VulkanRenderer::render_frame → pass UI` mantiene testo e immagini del client egui e riusa scratch CPU e capacità GPU. Confronta le rappresentazioni con la copia dello slot per delimitare le scritture, compresi casi limitati ai vertici o agli indici. Il formato GPU da 20 byte è comune. La resa completa di testo, atlanti e widget nativi sul percorso retained richiede ancora integrazione.

Su Intel Iris Xe, la build `f578c0f` con finestra nascosta e due frame in flight misura 10 ripetizioni da 60 frame per caso. Il caso statico da 10.000 widget raggiunge 1.214,94 FPS medi, con deviazione standard fra ripetizioni di 81,09 FPS e mediana del frame di 0,829 ms. Il tempo GPU medio del pass UI è 0,2095 ms. L'inizializzazione dei buffer avviene durante il warmup. Le scritture qui sotto sono byte su memoria host-visible per frame, con aggiornamenti raggruppati nello spazio dei vertici. [UI JSON](benchmarks/mandato14c_ui_vulkan.json)

| Widget modificati | Byte vertice modificati | Byte vertice scritti, massimo | Byte indici scritti | Allocazioni di buffer | P95 frame | P99 frame |
|---:|---:|---:|---:|---:|---:|---:|
| 0% | 0 | 0 | 0 | 0 | 0,961 ms | 1,052 ms |
| 1% | 1.600 | 16.128 | 0 | 0 | 1,049 ms | 1,189 ms |
| 10% | 16.000 | 159.488 | 0 | 0 | 1,259 ms | 1,715 ms |
| 100% | 160.000 | 1.592.400 | 0 | 0 | 1,776 ms | 2,135 ms |

Il percorso evita 2.070.120 byte per frame statico rispetto a una scrittura completa del formato corrente. La preparazione e la scrittura differenziale misurate dal profiler costano in media 0,564/0,674/1,081 ms per frame modificato al 1/10/100%. Il piano di confronto usa blocchi da 256 byte, raggruppa quelli adiacenti e passa alla copia completa se il carico supera metà buffer o 32 intervalli.

**Inventario trasferimenti — analizzato per percorso, misura parziale.**

| Categoria | Ingresso osservato | Misura o limite |
|---|---|---|
| Mesh, vertici e indici | Cache mesh Vulkan, staging ring e buffer dinamici per slot | Benchmark staging e contatori cumulativi disponibili. Inventario completo di allocazioni per asset aperto. |
| Materiali, trasformazioni, istanze | `RenderSceneCache` e buffer oggetti del pass indirect | Conteggi e byte SSBO di ultimo frame disponibili nel benchmark Vulkan. Upload e temporizzazione per singolo campo aperti. |
| Pose e skinning | Uniformi e vertici CPU skinnati applicati dopo fence dello slot | Sicurezza dello slot implementata. Profilazione per scheletro e aggiornamenti sparsi aperti. |
| Terreno e vegetazione | Mesh e istanze alimentano estrazione e draw comuni | Quota attribuibile per categoria aperta. |
| Particelle | Buffer alpha e additive transienti per slot | Il renderer evita gli upload dei batch assenti. Misure per stato attivo/disabilitato aperte. |
| Luci e ombre | Cache estrazione, uniformi per slot e pass depth | Tempi di preparazione nel benchmark Vulkan. Byte e aggiornamenti per singola luce/ombra aperti. |
| Indirect | Pass compute/SSBO e comandi di disegno | Contatori di invocazioni e upload disponibili. Telemetria separata di ogni buffer aperta. |
| Texture e font atlas | Texture Vulkan, delta egui, descriptor | La distruzione differita è sincronizzata. Byte, eviction e hot reload per categoria aperti. |
| Debug e NavMesh | Input di visualizzazione editore e geometrie del renderer | Misure dedicate aperte. |

## D. Ownership, alias e lifecycle

**Mesh — analizzate, modificate, integrate, validate in core e fisica.** Una definizione condivisa mantiene lo stesso handle attraverso i suoi alias. Gli aggiornamenti normali mantengono coerenti hash e ricerca inversa e invalidano il renderer quando cambia il contenuto o viene tolta l'ultima associazione. L'editing di una singola entità assegna una variante persistente al suo alias. L'editor usa il percorso per smoothing e LOD. Il test modifica una fra 100 istanze e verifica il round trip di salvataggio mantenendo le altre 99. Rapier resta proprietario di collider e corpi. Il sync delle collisioni statiche rivede la sorgente mesh debole e ricostruisce o rimuove i collider generati quando cambia. La verifica esercita sostituzione, eviction e raycast.

**Texture, coalescenza asincrona, budget e riferimenti — analizzati, parziale.** Il registry conta le definizioni mesh residenti. Il renderer gestisce i propri oggetti Vulkan e la fisica quelli Rapier. La texture residency per handle, il rilevamento della pressione condivisa RAM/VRAM, l'isteresi di eviction e le dipendenze forti/transitive fra tutti i consumatori restano aperti. Gli stati esemplificativi del registry non guidano ancora i loader asincroni reali. Condivisione del risultato, cancellazione concorrente, esito di worker in panic, generation token al cambio scena/progetto e limite di task pendenti non sono dimostrati. La verifica copy-on-write riguarda mesh e derivati, con materiali, texture, animazioni, skeleton, UI e prefab da verificare separatamente. [Lifecycle](architecture/RESOURCE_LIFECYCLE.md)

## E. Scheduling, ECS e inattività

**ECS — analizzato, modificato, integrato, validato con regressioni mirate.** La propagazione gerarchica attraversa alberi ampi, gestisce padri rimossi e ripristinati e termina con gerarchie profonde o cicliche. Un cambio di identità del `World` invalida l'estrazione anche con revisioni e numero di entità coincidenti. `WorldAccel` indicizza nomi, tag, famiglie e matrici. Le query spaziali effettive appartengono anche a strutture Rapier e gameplay. Modifiche strutturali, materiali globali o dirty set ampi possono ancora causare ricostruzioni della cache di rendering.

**Scheduling — analizzato, modificato e verificato sul thread host.** `SystemScheduler` registra le invocazioni effettive. Il fixed step conserva fronti di input in attesa attraverso frame che non eseguono uno step. Il pool globale Rayon serve animazione, Niagara SoA, preparazione texture e task world. MCP TCP usa un listener e worker per connessione, MCP stdio ha un worker, salvataggi asincroni ed export avviano thread dedicati alle rispettive operazioni. CPAL ha thread di controllo e callback. Il lavoro I/O, la latenza delle code, la contesa, la saturazione e il costo dei sistemi inattivi non sono stati rilevati in tutti gli host. Il costo idle dell'audio dispone di un scenario offline esplicito.

## F. Host, Blueprint, API, asset pipeline e qualità

**Standalone, editor e PIE — analizzati, consolidati in parte.** I due loop produttivi riusano lo step post-fisica di `GameSession`. Rendering e impostazioni video condividono il renderer. Startup, orchestrazione di avatar e animazioni, layer editor e shutdown conservano ancora percorsi specifici. Le API comuni usate nell'integrazione includono le operazioni mesh per istanza, i metodi di configurazione del renderer e l'interfaccia di caricamento di mesh cooked. Il confronto del boilerplate su tutte le operazioni del mandato resta aperto.

**Blueprint — analizzato, modificato, integrato, testato.** Cache temporanea per valutazione con chiave nodo/pin, riuso per dati con fan-out, budget di profondità/lavoro e gestione dei cicli. La suite verifica anche output multipli e letture attribuite a stati diversi. Il confronto prestazionale contro chiamate native e l'intero costo di dispatch rimangono aperti.

**Cooking e contenuti — analizzati, modifica integrata, test di round trip.** Il packager pubblica un manifest mesh e il runtime prova prima il payload `.emesh` verificato, con lettura compatibile degli export JSON precedenti. L'audit dry-run distingue file tracciati e riferimenti letterali candidati. Esamina 84 file di contenuto/plugin e rileva possibili riferimenti letterali per 21. Gli hash Git non mostrano duplicati esatti nel perimetro. Riferimenti indiretti, dati binari, discovery dinamico e contenuti esterni richiedono riscontro prima di qualsiasi rimozione. Nessun file di contenuto è stato rimosso. [Inventario JSON](benchmarks/mandato14c_content_inventory.json)

Nel benchmark release a cache calda, due mesh con 18.786 vertici e 110.592 indici occupano 501.536 byte cooked e 2.597.663 byte JSON. Su 10 ripetizioni, la mediana di lettura verificata è 1,744 ms per cooked e 9,711 ms per JSON. Il benchmark registra anche 2.000 tick Blueprint con mediana 6,8 µs e P99 42,1 µs. I dati Blueprint precedenti non sono una baseline equivalente per stimare il costo della cache per valutazione. [Architettura JSON](benchmarks/mandato14c_architecture.json)

**Game framework e plugin — analizzati.** Fondali pre-renderizzati e survival horror hanno plugin opzionali. Combat, GAS, veicoli, dialoghi e quest rimangono in `engine_gameplay`. Nessun trasferimento dei contenuti di Metallari vs Truzzi verso l'engine. Benchmark di packaging, verifica dei contenuti dinamici e isolamento di tutte le dipendenze specializzate restano parziali.

**Qualità video — analizzata, modificata, integrata e verificata nelle suite di migrazione.** Le impostazioni del progetto alimentano editor/PIE e standalone. Qualità dell'illuminazione globale, snapping, quantizzazione e scanline sono controlli indipendenti. Vecchi flag e campi sono accettati alla lettura e riscritti con nomi neutrali. Il limite software degli FPS è opt-in e accetta un valore numerico, con zero per gli FPS liberi. VSync e present mode dipendono da impostazioni esplicite e capacità Vulkan. L'export salva larghezza e altezza in pixel senza le precedenti soglie predefinite. Il vecchio preset CLI/MCP viene sostituito da `video-effects` e `engine.set_video_effects`. La risoluzione e la modalità finestra del menu Horror si applicano tramite Winit, secondo i modi supportati dal monitor.

## G. Verifica e criteri di completamento

I report precedenti indicano 287,87 FPS in `79ac001`, 258,69 FPS in `563e17e` e 209,85 FPS in `347776e`. Da `563e17e` a `347776e` la patch dell'1% passava da 20,4 a 49,8 µs. Il P99 riportato in `347776e` era 18,54 ms. Il runner versionato ricostruisce sorgenti esatti e raccoglie 10 avvii di benchmark per versione. Layout, geometria e campioni precedenti differiscono fra versioni. Il costo degli aggiornamenti parziali va interpretato considerando latenza per frame, dati modificati e span trasferito. [Mandato 13B](MANDATO_13B_FINAL_REPORT.md) · [Mandato 14](MANDATO_14_FINAL_REPORT.md) · [Mandato 14B](MANDATO_14B_FINAL_REPORT.md)

Il test di cambio scena headless esegue 50, 100 e 500 cicli, caricando mondi da disco e passando da simulazione, Rapier e Blueprint. Il P99 del frame osservato è 1,581/1,019/1,178 ms. Nel caso da 500 cicli il P99 di caricamento è 0,789 ms e quello di rilascio 0,215 ms. Il registry torna a 40.620 byte dopo ciascun rilascio dai 42.095 byte di picco. I 19 campioni di processo Windows rilevano picchi di working set e private bytes di 25.333.760 e 22.138.880 byte. Il campionamento rappresenta l'intero processo e non ha risoluzione per ogni singolo ciclo. [Cambi scena JSON](benchmarks/mandato14c_world_sim.json)

| Verifica | Stato |
|---|---|
| Correttezza Vulkan end-to-end, editor/PIE e screenshot | Parziale. La procedura distingue le modalità, i workload e le limitazioni. |
| Cambio scena reale integrato | Verifica del carico sintetico headless della simulazione. Resta aperto il soak con GPU, audio, VFX, streaming e UI simultanei sullo stesso percorso. |
| RAM/VRAM e startup | RAM del registry e contatori GPU del benchmark disponibili per i loro percorsi. Private bytes di editor/runtime, VRAM dell'intero processo, startup e soak comparativo restano da coprire. |
| Profiler | Byte UI e allocazioni integrati in renderer, pannello editor e snapshot già usate da CLI e MCP. La strumentazione completa per categoria di tutte le risorse resta aperta. |
| Comparazione storica | Dati preesistenti e procedura riproducibile. Una campagna completa con condizioni equivalenti resta un criterio di validazione distinto. |
| Criterio di completamento | Il mandato è parzialmente completato. Gli esiti delle verifiche mirate valgono soltanto per i carichi esercitati. |

`cargo test --workspace --locked --offline` sul branch di Marco ha superato 535 test. Il test di configurazione runtime legge una risoluzione esplicita di 9611 × 191, un limite di 173 FPS, un limite in background impostato separatamente e la qualità dell'illuminazione globale usata dal renderer. La verifica del menu su schermo resta fuori da questi risultati. [Integrazione di entrambi i branch](BRANCH_INTEGRATION.md)
