# Integrazione di modifiche-marco e modifiche-michele

Base comune `f62a85a`. La punta di Marco al momento dell'integrazione è `b3bb1c1` e quella di Michele è `3c334b6`. Il merge conserva i commit originali di entrambi i branch.

| Commit di Michele | Modifica osservata |
|---|---|
| `5ce6d93` | Usa tempo monotono per gli eventi egui. Mantiene coerente il riconoscimento di clic e doppi clic quando la frequenza di rendering varia. |
| `c251363` | Aggiunge l'interruttore dell'inspector NavMesh e modifica la rotazione del personaggio fermo o in mira con controlli Tank. |
| `afdfd29` | Protegge il salvataggio dei livelli durante il play test, ristabilisce la scena fisica al cambio mappa e corregge le sonde del piede escludendo il personaggio. |
| `b2f392c` | Corregge il blocco in crouch associato al controllo dello spazio sopra la capsula e sincronizza gli attori dopo il cambio livello. |
| `50d2bb5` | Introduce Enhanced Input con azioni, mapping, modificatori, trigger, rebinding e nodi Blueprint. |
| `a3a71ba` | Mette a disposizione asset ed editor per azioni e contesti di input nel Content Browser. |
| `c6c9f3b` | Emette `Started` prima di `Triggered` quando un'azione passa direttamente da inattiva a triggerata. |
| `22600d6` | Avvia gli eventi Blueprint di Pawn e GameMode in PIE e gestisce i pareggi dando precedenza al contesto di input aggiunto più di recente. |
| `22b5a81` | Salva e ricarica `input_rebindings.json`. Il diff effettivo riguarda i binding, mentre il titolo del commit cita l'idratazione degli asset Horror. |
| `486580c` | Completa le lettere disponibili, estende modificatori e trigger e aggiunge cattura tasti, preset di mapping, radar e debugger di input. |
| `3c334b6` | Applica `play_once` alle cutscene, sincronizza il movimento Tank per una nuova partita e stabilizza la selezione della camera quando i trigger si sovrappongono. |

Il merge integra il loop di simulazione condiviso di Marco, le impostazioni video indipendenti e il nuovo dispatcher Blueprint con le modifiche PIE di Michele. Il cambio livello in PIE conserva la configurazione fisica e i materiali del progetto, escludendo il play test da salvataggi e cronologia Undo. Nell'editor i cambi alle luci passano dal journal del mondo, così il renderer aggiorna la cache in uso.

I trigger one-shot mantengono la proprietà della camera fino all'uscita effettiva. Un collegamento a una camera assente o inattiva consente al controller di riprendere la selezione.

La cattura di un tasto per un mapping resta nell'editor dell'asset e la perdita di focus azzera gli stati fisici. L'evento Blueprint legge lo snapshot del dispatch, inclusi i singoli output memorizzati per pin. Le azioni disabilitate in pausa evitano rilasci sintetici. Il Content Browser rifiuta i nomi Enhanced Input già presenti nello stesso tipo di asset, anche in cartelle diverse o con maiuscole diverse. La registrazione segue la scrittura riuscita. Il menu Horror modifica la qualità GI condivisa preservando intensità e bloom.

Enhanced Input è esercitabile in editor e PIE. Il runtime standalone mantiene il proprio percorso di input e il formato di export non include ancora gli asset Enhanced Input. Rimangono da verificare i trigger di rilascio a livello di mapping e le pressioni e i rilasci raccolti nello stesso frame host.

Il test dei trigger camera copre l'uscita e il fallback singoli. La sequenza in cui un trigger one-shot viene scavalcato e poi ripristinato dopo l'uscita da un trigger a priorità superiore resta fuori copertura.

La suite `cargo test --workspace --locked --offline` ha superato 544 test sul candidato `b379652`, con zero fallimenti e zero test ignorati. Include i casi di duplicazione degli asset Enhanced Input, snapshot/pin Blueprint, pausa e proprietà dei trigger camera.
