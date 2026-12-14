# M61 · Personaggi, interfaccia e combattimento

14 dicembre 2026 · Stato parziale · [Report del gioco](https://github.com/marcocostanza/MetallariVsTruzzi/blob/main/REPORT_M61.md)

## Risultati misurati

Le prove confrontano build intermedie su Windows e RTX 3060. Le riprese con input ripetibili usano un passo di 30 Hz. I risultati si riferiscono alle singole scene descritte.

| Problema | Causa e modifica | Risultato | Da verificare |
|---|---|---|---|
| Oscillazione NPC 116 | La differenza di quota impediva di raggiungere il punto di pattuglia. Ora l’arrivo si misura sul piano, con passo limitato e senza teletrasporto di recupero. | 71 inversioni rapide prima, zero dopo, a camera e comandi invariati | Altri percorsi, pendenze e streaming |
| Doppioni | Un figlio con mesh poteva restare visibile dopo la disattivazione del genitore. Corretti gli aggiornamenti completi e incrementali. | Test di visibilità passato | Verificare anche trasparenze, ombre e rientro nel quartiere |
| Barre vita | Ordine per bersaglio, boss e ID. Stabilizzato lo spostamento dovuto alle altre etichette. Rimossa la pulsazione del reticolo. La sola presenza del boss in memoria non apre la barra. | Test di sovrapposizione e stabilizzazione passati. In heavy7 la barra globale non copre gli avversari in pattuglia | Gruppi numerosi, margini dello schermo, transizioni di camera |
| Band | Il comando B ora attiva e sospende il movimento dei tre compagni. | Su 594 campioni, Andrea corre in 266, Davide in 265 e Salvatore in 268. Tutti attendono per 219 campioni. | Percorsi lunghi, ostacoli e ritorno dopo streaming. Dario rimane referente della missione |
| Combattimento | L’IA avviava il recupero prima del controllo del danno. Ora la finestra può essere consumata una volta. Si usano le posizioni degli arti nella posa visibile. | In r5hits sette riduzioni di vita su quattro nemici e nove contatti con danno a Lorenzo. In guard8 cinque impatti in guardia, sei senza guardia e 59 fotogrammi di reazione HitHeadLight | Collisioni al muro, colpi simultanei e recupero fisico |
| Pacchetto errato | La CLI poteva copiare un vecchio runtime. Ora cerca il binario accanto alla CLI. | Verificata identità SHA-256 su un pacchetto di controllo | Ripetere dopo ogni distribuzione |

Per contare un’inversione si richiede uno spostamento superiore a 2,5 cm e un ritorno entro 5 mm dalla posizione iniziale in due fotogrammi. Questo criterio individua il pendolamento rapido e non misura ogni possibile sfarfallio grafico.

## Appoggio e deformazioni

Corretto il percorso di rotazione dei quaternioni. Il distacco del piede ora avviene gradualmente. Prima il cambio di ancoraggio poteva spostare la caviglia di mezzo metro in un solo fotogramma. Il massimo tra due fotogrammi consecutivi comprende la fase di volo del piede.

| Movimento | ik2 | stride6 | stride7 |
|---|---:|---:|---:|
| Camminata | 50,8 cm | 25,7 cm | 14,0 cm |
| Corsa | 49,9 cm | 50,6 cm | 44,1 cm |
| Sprint | 54,9 cm | 53,2 cm | 53,2 cm |

Il massimo in camminata si è ridotto del 72% circa. Il test sintetico di scivolamento in appoggio è tornato sotto 1 cm dopo che una prima modifica aveva prodotto 7,74 cm. In stride7 sono stati rilevati solo cinque appoggi stabili in camminata e due in corsa. Mancano campioni sufficienti per certificare lo sprint. Controllare ginocchia, polsi e piedi su gradini, marciapiedi e terreno inclinato.

## Avvio diretto · priorità bloccante

Avviando R7 direttamente dal menu Nuova partita, Lorenzo è risultato invisibile e i nemici sono apparsi come blocchi. Il file di integrità riporta sette mesh mancanti. Una prova R8 con cache delle texture non scrivibile ha riprodotto sette riferimenti mancanti e zero parti animate del protagonista. La stessa build con cache funzionante ha caricato il protagonista. È una causa riprodotta, da confermare nel contesto specifico del lancio R7.

La correzione verifica la scrittura nella cache prima di avviare i thread del renderer e prova la cartella utente e quella temporanea se necessario. La verifica finale richiede apertura diretta da un’altra directory, Nuova partita e controllo di Lorenzo, dei 20 NPC e di runtime_city_integrity.json. Ripetere con il launcher, da editor e in PIE. La cattura automatica da sola non certifica questi percorsi.

## Libreria e controlli

- [Libreria condivisa e istruzioni di ripristino](../assets/animations/mixamo/README.md). Verificati 39 FBX di base e 62 importazioni locali distinte. Il test di importazione e retargeting ha letto 101 file. Il secondo import ha aggiunto zero file.
- Il catalogo pubblico fornisce riferimenti e SHA-256. I nuovi FBX grezzi restano locali. Consultare la [FAQ Adobe](https://community.adobe.com/questions-696/mixamo-faq-licensing-royalties-ownership-eula-and-tos-589400?lang=en) prima di distribuire sorgenti Mixamo.
- Sui 49 FBX distinti nei download esistevano già copie locali. Verificate 11 corrispondenze M56. Per 53 voci storiche M55 il contenuto non coincide con le impronte attese. Due file unici senza identificazione attendibile restano fuori dalla libreria.
- 11 GLB esaminati per gerarchia e pesi. In una traccia con 20 NPC tutte le palette CPU variavano e la GPU registrava 20 dispatch. Il confronto visivo indipendente CPU/GPU per ogni rig resta aperto.
- Workspace R8 prima della modifica alla cache, 890 superati, zero falliti e 31 ignorati. Superati separatamente tre test del catalogo e quattro controlli Python dell’importatore. Non sommare questi conteggi, le suite si sovrappongono.
- Prova di durata R2 fermata su richiesta dopo 3.078,43 secondi e 249.383 fotogrammi. Eseguita insieme ad altre attività. Non vale come prova completa di un’ora o come benchmark. Restano aperti 30 minuti di gioco ordinario, Vulkan Validation Layers, parità editor e standalone e carichi da 50 e 100 NPC.

## Riproduzione

Usare un pacchetto isolato con le risorse autorizzate. Questi comandi creano una nuova traccia dal pacchetto selezionato.

    python -m unittest tools.test_import_shared_animations
    python tools/import_shared_animations.py
    cargo test -p engine_assets shared_
    python tools/m52bis/capture.py PACCHETTO PROVE passo "0:Yaw=0;45..108:W+Alt;109..145:W;146..190:W+Shift;205:Space;258:C" --frames 300 --follow --trace
    python tools/m52bis/audit_motion.py PROVE/passo.log
    python tools/m52bis/inspect_capture.py PROVE/passo.mp4

I filmati, le registrazioni integrali e i binari di prova sono conservati localmente. I dati pubblicati qui sono aggregati.
