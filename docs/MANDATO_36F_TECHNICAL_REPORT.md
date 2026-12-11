# Mandato 36-F — Consolidamento di animazione, RTX e crowd

Checkpoint **parziale**, branch locale `mandato-36f` a partire da `d553eb8`. Prove eseguite su Ryzen 9 9900X, GPU NVIDIA RTX 5060 Ti 16 GB. I 15 SHA-256 degli asset privati coincidono con 36-E. Nessuna pubblicazione; i dati grezzi, le catture, i log e i binari sono in `D:/Storage/RedDragonEngine-Evidence/mandato36f/`.

## WS00 — Baseline e costo dei passaggi

Remy/Fast Run, Raster TAA nativo 1080p, 48 frame di warm-up e 180 misurati, 3 ripetizioni per configurazione, validation disattivata. I binari 36-D e 36-E sono alternati nel confronto a 250.

| Binario | Personaggi | FPS, mediana e range | Frame GPU medio, mediana | Skin GPU medio, mediana | Byte logici compute | Device-local |
|---|---:|---:|---:|---:|---:|---:|
| `1a5fd58` | 250 | 74,55 (73,01–74,94) | 9,237 ms | 5,174 ms | 1.116.126.000 | 2.145,86 MiB |
| `d553eb8` | 250 | 74,17 (68,09–74,61) | 9,302 ms | 5,229 ms | 779.961.000 | 1.723,98 MiB |
| `d553eb8` | 500 | 36,94 (32,78–37,09) | 17,644 ms | 10,601 ms | 1.559.922.000 | 2.935,73 MiB |

La coppia storica 76,11 vs 73,20 FPS si riduce a **0,38 FPS** fra le mediane delle repliche. A 250 le mediane CPU passano da `0,657 → 0,687 ms` per l'animazione, `0,715 → 0,738 ms` per la coda posa e `2,245 → 2,253 ms` per la registrazione compute. Nel terzo run a 250, 36-E peggiora soprattutto nella coda posa CPU (1,190 ms) e nella registrazione compute CPU (2,878 ms); la deformazione GPU rimane a circa 5,23 ms. La differenza mediana `GPU frame − skin GPU` è circa `4,063 → 4,073 ms` e copre anche le altre operazioni GPU: non è in sé un timestamp del Raster. Le variazioni e il ridotto numero di campioni non consentono di attribuire causalmente il divario storico al morph.

RTX Balanced 1080p su 24 acquisizioni Remy, prime 3 escluse, tre ripetizioni per modalità: refit `0,1651 / 0,1677 / 0,1654 ms`, rebuild `0,9264 / 0,9813 / 0,9694 ms` per deformazione e AS insieme. Le mediane replicano la conclusione di 36-E, pur con variabilità fra i run.

## WS01–WS02 — Normali, tangenti e morph

- **`VERIFIED_LIVE`**: inverse-transpose per le normali dopo morph e LBS, anche con scala non uniforme e trasformazione di determinante negativo. Con il secondo set che influenza il joint 270, massimi per componente rispetto alla reference CPU: hit `6,557e-7 m`, normale `1,401e-5`, radiance non illuminata `8,616e-5`. Test su mesh sintetica.
- **`VERIFIED_LIVE`**: il normal mapping usa la base ortonormale ricostruita da UV e posizioni deformate. Con una normal map RGB nota e due pesi morph, errore massimo della normale `0,01404` dalla vista Normals PNG Raster e `1,228e-5` dal readback RTX. Sono percorsi shader live, con quantizzazione PNG per Raster. **`PARTIAL`**: le delta tangent in input sono preservate (tre target `Lift` importati), ma la tangente authorata non è ancora skinnata né consumata; non è un test di tangent skinning authorato.
- **`VERIFIED_LIVE`**: 24 frame per backend di track glTF STEP, LINEAR e CUBICSPLINE su due target e tre primitive; al frame centrale i pesi sono rispettivamente `[0, 1]`, `[0.5, 0.5]`, `[1, 0]`. Il tempo della spline scala le derivate secondo la distanza fra chiavi. La fixture è originale, generata da `tools/mandato36f/morph_fixture.py`.
- **`VERIFIED_LIVE`**: `JOINTS_1/WEIGHTS_1` importati e consumati su CPU/GPU, con due set FP32 per un massimo di otto influenze. La prova live verifica il contributo del joint 270; il test del packing copre otto influenze attive. Oltre 64 joint *influenti per mesh* si usa la CPU, senza tagliare i joint della palette. È distinto da un rig con più di 256 joint complessivi, verificato con un sottoinsieme piccolo.
- **`PARTIAL`**: i pesi importati entrano nella pipeline di posa. In standalone il controller del giocatore campiona e miscela i track associati ai clip: la fixture impacchettata ha registrato tre parti guidate dai track, tre refit e zero errori Vulkan. Il default del nodo STEP `[0,8,0,2]` prevale su quello della mesh `[0,1]`; i delta seguono le trasformazioni di import. Morph-only non skinnato nel workflow, layers, additive, preset facciali, keyframe editing e timeline restano aperti.

## WS03 — Geometria dinamica RTX

Le pose CPU passano a Raster, preservando la deformazione anche quando RTX era richiesto. La causa è esposta in editor e in standalone. Il passaggio CPU→GPU ripristina il renderer RTX della scena; lo spegnimento di RTX dinamico con una posa attiva produce anch'esso un fallback esplicito nel viewport. Il path tracer e le API RTX offscreen non ereditano questo fallback.

Verifica live di specchio, ombra e GI: la mesh animata è intorno a `x=6 m`, oltre il frustum al suo centro (`x≈4,3 m` a quella profondità). Camera e trasformazioni world restano ferme fra le pose. Nei cinque pixel, per il riflesso, la media delle differenze massime per canale è `0,40459` fra A/B e `0` fra A/A ripetuti; per l'ombra è `4,97188` e `0,40156`. Nella prova GI isolata (riflessi, luce diretta e contact shadows esclusi), la dominante rossa media su 60 campioni per posa passa `1,665 → −0,136 → 2,006`. Evidenze PNG A/B/A e dati lineari in `captures/rtx-final/`. Sono fixture isolate dal resto della scena, passate attraverso il renderer live.

Telemetria F8: timestamp GPU di skin/morph (un dispatch per mesh), gather, BLAS dinamiche, TLAS e ray query. Run 36-F con validation, Remy Balanced 1080p, medie sulle ultime 21 acquisizioni: `0,0030`, `0,0213`, `0,1835`, `0,0143`, `0,9077 ms`. I valori includono le dipendenze fra i gruppi; non sono un benchmark assoluto. BLAS build/refit distinguibili via contatori e run controllati; manca il timing separato per un frame misto. Il TLAS conserva gli intervalli scratch disgiunti. Non è integrata una politica adattiva di rebuild basata sulla qualità di traversal.

Tre repliche finali per modalità, validation disattivata, stesso Remy 1080p Balanced, 63 frame sulle ultime 21 acquisizioni per run: mediana delle medie GPU **0,2265 / 1,3662 ms** per l'intero gruppo deformazione/AS e **0,1869 / 1,3261 ms** per le sole BLAS dinamiche (refit/rebuild). Ray query quasi invariata (`0,918 / 0,919 ms`); GPU totale **1,462 / 2,601 ms**. Il kernel e le barriere fra gruppi sono cambiati rispetto al binario 36-E: il confronto appaiato più diretto è refit/rebuild entro lo stesso binario.

## WS04 — Rendering temporale

**`VERIFIED_LIVE`**: 20 casi Raster. Due istanze condividono la stessa posa corrente/precedente e un dispatch, con motion world differente; errori NDC massimi `3,064e-5` / `1,553e-5`. Il resize fisico invalida la history ed è verificato su 8.212 pixel interni. Il caso camera-only misura l'output del resolve con riferimento geometrico indipendente: massimo `0,0717 px` su 7.623 pixel interni. L'errore della prima replica (`0,813 px`) era nel riferimento, che non azzerava l'indice Halton dopo il rebuild della swapchain.

**`NOT_IMPLEMENTED`**: motion RTX deformato e denoising RTX dinamico; la history resta disabilitata. Mancano identità stabili di superficie e primitive, posizione precedente interpolata dai baricentrici, reiezione su disocclusioni e test regionali su riflessi e GI temporali. I cambi Mesh/Skeleton LOD non sono coperti dal probe Raster.

## WS05–WS07 — LOD, riuso, memoria

Il runtime può ridurre i campioni scheletrici degli NPC per distanza, con isteresi e stride configurabile, senza rallentare il clock di gioco, gli attacchi o le decisioni. Posa visiva tenuta fra aggiornamenti; tier lontani aggiornati anche se fuori camera. Attacco, prossimità al giocatore e cambi stato possono anticipare il campionamento. Non implementati skeleton LOD, interpolazione temporale delle pose tenute e peso screen-space.

Nel benchmark le coorti condividono mesh, palette e risultato deformato corrente/precedente. La chiave è costruita per un solo asset e una sola clip compatibile con fasi distinte; ogni entità conserva la propria trasformazione world. Non è una cache generale: mancano budget/eviction e compatibilità fra retarget, clip, LOD e morph eterogenei.

Indipendentemente dalle coorti, `RDE_SKIN_SOURCE_SHARING=1` deduplica i buffer immutabili di input (indici palette compattati, pesi e delta morph position/normal). Il confronto include byte esatti oltre all'hash. Il buffer è rilasciato quando l'ultima mesh attiva o in ritiro lo lascia; le palette e gli output restano per posa. A 50 istanze full quality, prova con validation: 343 binding riusati, `134.962.380` byte compute logici, `760,55 MiB` device-local. Non c'è suballocazione Vulkan né attribuzione completa della residency per categoria. I byte di texture, target, scratch, arena, BLAS e TLAS sono presenti nella telemetria RTX.

## WS08–WS10 — Editor e progetto giocabile

Il debugger personaggi mostra motivi del fallback RTX, timestamp, dispatch e riuso input misurati. Gli slider morph del debugger sovrascrivono davvero i pesi della posa PIE (`INTEGRATED_UNVERIFIED` nel workflow interattivo con morph). Sono override di preview, non preset persistenti. Il flusso retargeting di Character Studio è quello preesistente; manca una nuova qualifica completa di mapping e IK.

`tools/mandato36f/crowd_sandbox.py` genera un progetto ordinario a partire da Character Studio e dai Remy/Zombie già distribuiti nel repository: scena persistente, archetipi nemici, collisione pavimento, coperture, materiali PBR e illuminazione, configurazione runtime Survival Horror. Non copia asset privati. Il runtime usa la simulazione e l'arma preesistenti, con F6 per i numeri di NPC configurati. Standalone verificato con 10 e 50 NPC attivi; a 50, 107 mesh compute in Raster, 107 refit RTX e zero errori Vulkan. Il frame Raster campionato valuta 40/50 NPC, tier `[30,20,0,0]`. Restano la verifica interattiva dei controlli, editor/PIE, gli ambienti locali e gli effetti DragonVault dedicati.

Il progetto ottimizzato è stato aperto ed esportato dall'editor. Il pacchetto conserva densità `[10, 50]` e stride `[1, 2, 4, 8]`. Il suo eseguibile, lanciato dalla directory dell'export, carica 10/50 NPC attivi, sette parti del giocatore e zero errori Vulkan. Questa è una prova di packaging e startup, non di authoring, salvataggio interattivo o gameplay completo.

## WS11–WS15 — Qualifica e stato

Workspace seriale: **746** passati, zero falliti, 26 ignorati; **26** opt-in renderer passati con Core/Sync, e **13** DragonVault passati eseguendo il binario da una CWD esterna. L'inventario finale conferma **15 hash SHA-256 invariati**. Il probe GPU-assisted ha zero errori e sei warning del callback della layer (opzioni non disponibili e costo della strumentazione shader); i log non sono filtrati. Il round-trip `.emesh` verifica la conservazione di default morph, delta tangent, tangenti, UV1 e secondo set di pesi; i pacchetti precedenti restano leggibili e il fingerprint DDC cambia per rigenerare i dati derivati mancanti.

### Benchmark crowd

Raster TAA 1080p, Remy/Fast Run, 48 warm-up e 180 campioni, tre repliche, layer disattivate. FPS e p95 sono mediane delle statistiche per run. Le coorti di benchmark usano fasi diverse della **stessa** clip e dello stesso rig; lo scenario sincronizzato condivide una sola fase. Il carico è quello del viewport di laboratorio, non del sandbox.

| Istanza / variante | FPS | p95 wall | Dispatch/frame | Byte logici compute |
|---|---:|---:|---:|---:|
| 100 CPU full quality | 21,53 | 48,678 ms | 0 | 0 |
| 100 GPU full quality | 170,39 | 6,294 ms | 700 | 311.984.400 |
| 250 GPU full quality | 65,87 | 16,117 ms | 1.750 | 779.961.000 |
| 250 GPU full quality, input immutabili condivisi | 89,32 | 12,059 ms | 1.750 | 673.095.180 |
| 500 GPU full quality | 31,79 | 33,141 ms | 3.500 | 1.559.922.000 |
| 500 GPU full quality, input immutabili condivisi | 43,73 | 24,186 ms | 3.500 | 1.345.761.180 |
| 500 GPU + stride visuale 1/2/4/8 | 62,14 | 17,493 ms | 1.312,38 | 1.559.922.000 |
| 500 GPU, 12 coorti | 125,10 | 8,469 ms | 84 | 37.438.128 |
| 500 GPU, una coorte sincronizzata | 133,71 | 7,871 ms | 7 | 3.119.844 |
| 1.000 GPU, 12 coorti | 68,66 | 15,778 ms | 84 | 37.438.128 |

Senza il riuso degli input, il full quality regredisce rispetto alla replica 36-E sia a 250 (**74,17 → 65,87 FPS**, skin GPU **5,229 → 6,917 ms**) sia a 500 (**36,94 → 31,79 FPS**, skin GPU **10,601 → 13,878 ms**). Il confronto fra binari non isola il costo delle normali affini da quello delle modifiche al kernel per il secondo set.

Con riuso degli input immutabili, i tre run misurano mediane **89,32 / 43,73 FPS** a 250/500. A pari triangoli, draw, dispatch e vertici elaborati, lo skinning medio mediano diventa **3,544 / 7,031 ms**. I byte logici scendono del **13,7%** su entrambi i carichi; device-local **1.715,55 / 2.935,73 MiB**, senza un calo equivalente nella metrica heap. Il riuso è opt-in; la misura non implica un miglioramento di default né un risparmio di residency dello stesso ordine.

Con la camera panoramica a 500, tutti i personaggi entrano nel tier lontano (stride 8, circa 62,5 pose ricampionate/frame e 4,02 milioni di vertici dispatchati in media). Il caso non prova la qualità di un mix di livelli. Le coorti da 12 deformano 257.508 vertici per frame e permettono anche di raggruppare i draw: da 3.501 a 85 a 500, con gli stessi 17.598.012 triangoli inviati. Device-local **2.935,73 → 614,30 MiB** a 500; **622,73 MiB** a 1.000 con coorti. Il guadagno wall combina riuso compute e batching. Oltre 60 FPS qui non prova il target con stati eterogenei, combinazione LOD+sharing o gioco reale.

La matrice include anche 1, 10 e 50 full quality a 1080p e 12 coorti a 1440p/250 (199,81 FPS) e 4K/100 (287,25 FPS); entrambi i test ad alta risoluzione verificano la risoluzione interna nativa. Nessun run a 2.000, nessun benchmark interattivo del sandbox.

### Soak Raster

Il primo tentativo conservava 50 Remy in Raster TAA 1080p con Core/Sync e alternava CPU/GPU e 3/2 slot ogni 300 s. Ultimo campione a **1.735,52 s (28 min 55,5 s)**, senza errori Vulkan nei campioni e senza segnalazioni `DEVICE_LOST`. Dopo il primo passaggio su CPU la memoria device-local campionata si stabilizza su due livelli: **1.078,86 MiB GPU / 1.163,23 MiB CPU**; basso incremento del working set fra le ultime finestre CPU (`373,73–373,77` → `374,19–374,27 MiB`).

Il retry, con timeout più ampio e riuso degli input, ha eseguito la sequenza GPU/2 → CPU/3 → GPU/2 e si è fermato a **839,11 s (13 min 59,1 s)**, frame campionato **59.208**. Il callback Vulkan era a `0/0/0` nell'ultimo campione di ciascuna finestra; il log non riporta `DEVICE_LOST`. Entrambe le esecuzioni si sono interrotte senza scrivere il JSON finale. La causa non è stata identificata; i due intervalli non formano una prova continua. Non è verificato il requisito dei 30 minuti, né sono qualificati il recupero dopo despawn o il soak RTX.

| WS | Stato | Evidenza o lavoro residuo |
|---:|---|---|
| 00 | `VERIFIED_LIVE` | Tre repliche di baseline Raster e RTX, evidenze 36-E e hash. |
| 01 | `PARTIAL` | Normali affini, due set di skin e TBN derivata verificati; stream tangenti authorate non skinnato. |
| 02 | `PARTIAL` | Track glTF e riproduzione verificati; workflow facciale da completare. |
| 03 | `PARTIAL` | Coerenza RTX, riflesso e ombra offscreen e GI verificati in fixture live; mancano traversal adattivo e copertura completa dei cambi scena/profilo/LOD. |
| 04 | `PARTIAL` | Raster 20 casi, inclusi coorti, resize fisico e camera-only nel resolve; RTX motion e history deformata non implementati. |
| 05 | `PARTIAL` | Stride e isteresi; skeleton LOD, interpolazione, significance e controlli editor aperti. |
| 06 | `PARTIAL` | Riuso reale in coorti omogenee; manca cache di produzione generalizzata. |
| 07 | `PARTIAL` | Riuso consolidato nel carico compatibile e telemetria; pool/suballocation/residency per categoria aperti. |
| 08 | `PARTIAL` | Resta il workflow precedente; mancano replay completo dell'editor e preset nuovi. |
| 09 | `PARTIAL` | Progetto aperto in editor e standalone 10/50 NPC; piena vertical slice e prova interattiva aperte. |
| 10 | `PARTIAL` | Telemetria RTX/fallback reali, slider e pausa/step di preview collegati; authoring timeline e controlli LOD/budget non completati. |
| 11 | `PARTIAL` | 45 ripetizioni Raster 36-F e sei run finali RTX; mancano 2.000, RTX Ultra comparativo e workload di gioco. |
| 12 | `BLOCKED` | Due soak Raster si sono interrotti a 28:55 e 13:59 senza riepilogo finale; causa non identificata. Manca soak RTX con alternanze. |
| 13 | `PARTIAL` | Workspace, renderer opt-in, DragonVault, Vulkan, asset hash e probe live; nessuna qualifica multi-GPU. |
| 14 | `PARTIAL` | Criteri di chiusura complessivi non raggiunti. |
| 15 | `PARTIAL` | Rapporto, handoff, confronto cumulativo e indice. |

[Evidenze e CSV](benchmarks/mandato36f/README.md) · [Handoff e comandi](MANDATO_36F_HANDOFF.md) · [Sintesi della serie](MANDATO_36_SERIES_SUMMARY.md).
