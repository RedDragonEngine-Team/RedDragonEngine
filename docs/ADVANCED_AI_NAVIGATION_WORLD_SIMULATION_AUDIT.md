# Advanced AI, Navigation & World Simulation — audit e piano di implementazione

## Stato iniziale verificato

Il repository contiene già sistemi utili, ma molte capacità nominate nella UI o nei commenti non sono ancora integrate come runtime generico:

| Area | Implementato | Lacuna osservata |
|---|---|---|
| Decisioni | BT e blackboard per `EnemyAIController`; editor BT dedicato | BT, utility, state machine e task non condividono un runtime/asset schema; blackboard è una mappa stringa con errori di tipo silenziosi; StateTree, planner e task asincroni riusabili assenti |
| Percezione | FOV/raggio, suono e danno | Nessun raycast d’occlusione, riconoscimento/tag/fazione, memoria con confidenza e decadimento per ricordo, o bus di comunicazione NPC |
| Navigazione | A* 8 direzioni su una singola griglia XZ | Una modifica forza un rebake completo; coordinate fuori bounds si agganciano ai bordi; mancano costi aree, layers, link, avoidance e gerarchia tiled |
| Combattimento NPC | Zombie riusa abilità/combat del gameplay e token di gruppo | La selezione tattica è una routine locale; il posizionamento non conosce navmesh/ostacoli; target e token non sono partizionati per gruppo/bersaglio |
| Città/traffico | Road graph direzionale, segnali, `TrafficAgent` IDM semplificato, modello urbano/OSM | Non c’è un ciclo di simulazione urbano unico che collega corsie, segnali, pedoni, orari, destinazioni e streaming; conflitti agli incroci e regole di precedenza assenti |
| Folla | Pedoni su singolo waypoint e panic flee; LOD per distanza | Aggiornamento O(n), nessuna query spaziale/local avoidance, densità, flussi, gruppi o ingorghi; stato virtuale senza persistenza/transizione |
| Scheduling/LOD | LOD veicoli e civilian crowd radius | Nessun budget condiviso per agente, frequenze scaglionate, richieste path asincrone o diagnostica per agente |
| Editor/API | Editor BT/blackboard e pannello NavMesh manuale | Mancano inspector navmesh/percezione, routine, profiler AI e preset condivisi; CLI non verifica in scene distinte i sistemi elencati |

## Sequenza di lavoro

1. Consolidare un runtime AI generico con blackboard schema tipizzato, asset decisionali serializzabili, priorità/interruzioni, memoria/eventi e task cancellabili; migrare il controller nemici senza duplicare le regole.
2. Esporre percezione con FOV/occlusione e memoria a confidenza decrescente, includendo stimoli da fisica/audio/danno e comunicazione configurabile tra agenti.
3. Conservare `NavGrid` come adapter compatibile, aggiungendo NavMesh tiled incrementale con query fuori tile esplicite, costi, layer, link e richieste path con budget.
4. Aggiungere query spaziali e local avoidance per pedoni/NPC, scheduling AI/Simulation LOD e stato serializzabile per transizioni individuale/aggregata.
5. Collegare percorsi pedonali e stradali ai dati urbani generici, rendere le routine parametriche e separare le regole del motore dai contenuti di un singolo progetto.
6. Fornire strumenti Editor/Blueprint/CLI e scene indipendenti per BT/StateTree/Utility, percezione, navmesh, folla, traffico e integrazione gameplay. Documentare esplicitamente le capacità non ancora validate.

Ogni fase deve avere test deterministici di correttezza e benchmark progressivi. I benchmark dichiarano sistema operativo, CPU, build mode, numerosità e qualità simulata; non trasformano un numero sintetico in una dichiarazione di capacità live.

## Stato dopo l'implementazione

### Capacita' presenti nel branch

- `engine_gameplay::ai_framework` fornisce asset serializzabili per Behavior Tree, State Machine, State Tree e Utility AI, validazione strutturale, arbitraggio condiviso di priorita'/interruzioni e scheduler asincrono con token di generazione e budget per tick. Il controller nemico usa ora l'arbitraggio di priorita' comune. Il pannello decisionale consente di modificare asset, validare, eseguire un probe di condizioni, salvare/caricare JSON in `Content/AI/Decisions`.
- Il blackboard mantiene l'API legacy e aggiunge schema con ID stabili, tipi, default, chiavi obbligatorie/persistenti e rifiuto dei valori di tipo errato.
- La percezione aggiunge FOV, callback di occlusione, riconoscimento per faction/tag, stimoli attribuiti, trasmissione acustica fornita dal chiamante, memoria con confidenza/decadimento e bus NPC limitato per gruppo/raggio/fazione/TTL. Per integrarla con fisica, materiali e audio, il gioco deve fornire le callback/query reali.
- `TiledNavMesh` supporta tile/layer, routing gerarchico, costi, rebuild selettivo da bounds, link off-mesh e JSON. `NavGrid` rifiuta coordinate fuori griglia e diagonali che tagliano gli angoli. L'editor mostra un inspector/demo tiled distinto dal pannello NavGrid preesistente.
- La folla legacy usa una griglia spaziale e hysteresis LOD. `UrbanSimulation` aggiunge grafi pedonali/stradali generici, routine giornaliere, attraversamenti e classi di route, prenotazioni FIFO agli incroci, local avoidance, gruppi, eventi ambientali, LOD e contatori per tick. Il traffico aggiunge IDM configurabile, segnali, precedenza, limiti di velocita' e LOD.
- Il CLI offre `engine-cli validate-decision-asset <file.json|file.ron>`. Il Blueprint mantiene nodi esistenti di movimento, ricerca per tag e line-of-sight; gli asset multi-modello non sono ancora valutabili direttamente da Blueprint.
- I test di stress riproducibili di pedoni e veicoli esercitano 100, 1.000 e 5.000 agenti, registrando aggiornamenti, LOD, candidati vicini e tempi. Sono test sintetici: non certificano capienza hardware o framerate live.

### Limiti ancora aperti (non dichiarare come supportati)

- L'editor tiled usa una regione dimostrativa e non un baker della geometria di scena; il conteggio dirty e' globale. Il runtime non e' ancora collegato allo streaming del World Partition, a richieste path asincrone o a invalidazione automatica da modifiche fisiche. Scale, porte, salti, arrampicata, acqua e aria possono essere rappresentati solo tramite layer/link generici, non hanno traversal controller specifici.
- Le callback di percezione sono API disponibili, ma il ciclo di gameplay esistente resta compatibile e non fornisce automaticamente query Rapier, occlusione audio/materiale o distribuzione degli stimoli. Il bus non e' ancora gestito da un sistema ECS globale.
- Le routine urbane e i grafi sono API dati generiche, non un plugin completo collegato all'importatore GIS/OSM o al generatore cittadino. Semafori e riserve agli incroci sono componenti utilizzabili, ma manca ancora un coordinatore semaforico globale, integrazione di fermate/orari autobus, ingresso/uscita reale dagli edifici, eventi incidenti completi e streaming della popolazione.
- LOD aggregato/dormiente conserva agenti e report in memoria; manca ancora persistenza su disco/streaming per popolazioni fuori scena. I benchmark non sono stati rilevati su una macchina di riferimento dedicata.
- L'editor decisionale e il CLI validano asset; il probe usa flag dichiarativi, non sostituisce una sessione runtime/debugger collegata agli agenti in PIE. Blueprint/script non espongono ancora tutti i modelli decisionali, blackboard tipizzati, scheduler, routine e inspector percezione.
- Nessuna scena indipendente completa per percezione, folla, traffico e simulazione urbana, ne' verifica end-to-end di NPC/pedoni/veicoli nel progetto Metallari vs Truzzi e' stata eseguita in questa fase. Il combattimento NPC usa gia' framework condivisi in test esistenti, ma non e' stato collegato qui un controller tattico completo per schivate, parate, combo, equipaggiamento e path-aware positioning.

### Verifiche eseguite

- `cargo test -p engine_gameplay`: 112 passati, 0 falliti.
- `cargo test -p engine_world`: 68 passati, 0 falliti.
- `cargo test -p engine_cli validate_decision_asset`: 2 passati, 0 falliti.
- `cargo check -p engine_editor` e `cargo check -p engine_cli`: completati.
- `git diff --check`: nessun errore di whitespace.
