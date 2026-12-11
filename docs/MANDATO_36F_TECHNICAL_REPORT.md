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

RTX Balanced 1080p su 24 frame Remy, primi 3 esclusi, tre ripetizioni per modalità: refit `0,1651 / 0,1677 / 0,1654 ms`, rebuild `0,9264 / 0,9813 / 0,9694 ms` per deformazione e AS insieme. Le mediane replicano la conclusione di 36-E, pur con variabilità fra i run.

## WS01–WS02 — Normali, tangenti e morph

- **`VERIFIED_LIVE`**: inverse-transpose per le normali dopo morph e LBS, anche con scala non uniforme e trasformazione di determinante negativo. Con il secondo set che influenza il joint 270, massimi per componente rispetto alla reference CPU: hit `6,557e-7 m`, normale `1,401e-5`, radiance non illuminata `8,616e-5`. Test su mesh sintetica.
- **`VERIFIED_LIVE`**: il normal mapping usa la base ortonormale ricostruita da UV e posizioni deformate. Con una normal map RGB nota e due pesi morph, errore massimo della normale `0,01404` dalla vista Normals PNG Raster e `1,228e-5` dal readback RTX. Sono percorsi shader live, con quantizzazione PNG per Raster. **`PARTIAL`**: le delta tangent in input sono preservate (tre target `Lift` importati), ma la tangente authorata non è ancora skinnata né consumata; non è un test di tangent skinning authorato.
- **`VERIFIED_LIVE`**: 24 frame per backend di track glTF STEP, LINEAR e CUBICSPLINE su due target e tre primitive; al frame centrale i pesi sono rispettivamente `[0, 1]`, `[0.5, 0.5]`, `[1, 0]`. Il tempo della spline scala le derivate secondo la distanza fra chiavi. La fixture è originale, generata da `tools/mandato36f/morph_fixture.py`.
- **`VERIFIED_LIVE`**: `JOINTS_1/WEIGHTS_1` importati e consumati su CPU/GPU, con due set FP32 per un massimo di otto influenze. La prova live verifica il contributo del joint 270; il test del packing copre otto influenze attive. Oltre 64 joint *influenti per mesh* si usa la CPU, senza tagliare i joint della palette. È distinto da un rig con più di 256 joint complessivi, verificato con un sottoinsieme piccolo.
- **`PARTIAL`**: i pesi importati entrano nella pipeline di posa. In standalone il controller del giocatore campiona e miscela i track associati ai clip: la fixture impacchettata ha registrato tre parti guidate dai track, tre refit e zero errori Vulkan. Il default del nodo STEP `[0,8,0,2]` prevale su quello della mesh `[0,1]`; i delta seguono le trasformazioni di import. Morph-only non skinnato nel workflow, layers, additive, preset facciali, keyframe editing e timeline restano aperti.

## WS03 — Geometria dinamica RTX

Le pose CPU passano a Raster, preservando la deformazione anche quando RTX era richiesto. La causa è esposta in editor e in standalone. Il passaggio CPU→GPU ripristina il renderer RTX della scena; lo spegnimento di RTX dinamico con una posa attiva produce anch'esso un fallback esplicito nel viewport. Il path tracer e le API RTX offscreen non ereditano questo fallback.

Verifica live di specchio, ombra e GI: la mesh animata è intorno a `x=6 m`, oltre il frustum al suo centro (`x≈4,3 m` a quella profondità). Camera e trasformazioni world restano ferme fra le pose. Nei cinque pixel, per il riflesso, la media delle differenze massime per canale è `0,40459` fra A/B e `0` fra A/A ripetuti; per l'ombra è `4,97188` e `0,40156`. Nella prova GI isolata (riflessi, luce diretta e contact shadows esclusi), la dominante rossa media su 60 campioni per posa passa `1,665 → −0,136 → 2,006`. Evidenze PNG A/B/A e dati lineari in `captures/rtx-final/`. Sono fixture isolate dal resto della scena, passate attraverso il renderer live.

Telemetria F8: timestamp GPU di skin/morph (un dispatch), gather, BLAS dinamiche, TLAS e ray query. Run 36-F con validation, Remy Balanced 1080p, medie su ultimi 21 frame: `0,0030`, `0,0213`, `0,1835`, `0,0143`, `0,9077 ms`. I valori includono le dipendenze fra i gruppi; non sono un benchmark assoluto. BLAS build/refit distinguibili via contatori e run controllati; manca il timing separato per un frame misto. Il TLAS conserva gli intervalli scratch disgiunti. Non è integrata una politica adattiva di rebuild basata sulla qualità di traversal.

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

## WS11–WS15 — Qualifica e stato

Workspace seriale: **746** passati, zero falliti, 26 ignorati; **26** opt-in renderer passati con Core/Sync, e **13** DragonVault passati eseguendo il binario da una CWD esterna. L'inventario finale conferma **15 hash SHA-256 invariati**. Il probe GPU-assisted ha zero errori e sei warning del callback della layer (opzioni non disponibili e costo della strumentazione shader); i log non sono filtrati. Il round-trip `.emesh` verifica la conservazione di default morph, delta tangent, tangenti, UV1 e secondo set di pesi; i pacchetti precedenti restano leggibili e il fingerprint DDC cambia per rigenerare i dati derivati mancanti.

### Soak Raster

Il primo tentativo conservava 50 Remy in Raster TAA 1080p con Core/Sync e alternava CPU/GPU e 3/2 slot ogni 300 s. Ultimo campione a **1.735,52 s (28 min 55,5 s)**, senza errori Vulkan nei campioni e senza segnalazioni `DEVICE_LOST`. Il processo è uscito senza JSON finale, quindi questa prova **non** soddisfa il soak da 30 minuti. Dopo il primo passaggio su CPU la memoria device-local campionata si stabilizza su due livelli: **1.078,86 MiB GPU / 1.163,23 MiB CPU**; basso incremento del working set fra le ultime finestre CPU (`373,73–373,77` → `374,19–374,27 MiB`). Non dimostra l'assenza di leak o il recupero dopo despawn. Il secondo tentativo è avviato separatamente con timeout più ampio.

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
| 11 | `PARTIAL` | Baseline riprodotta; matrice di carico limitata ai profili verificati. |
| 12 | `PARTIAL` | Primo soak Raster troncato a 28:55; retry avviato; manca soak RTX con alternanze. |
| 13 | `PARTIAL` | Workspace, renderer opt-in, DragonVault, Vulkan, asset hash e probe live; nessuna qualifica multi-GPU. |
| 14 | `PARTIAL` | Criteri di chiusura complessivi non raggiunti. |
| 15 | `PARTIAL` | Rapporto, handoff, confronto cumulativo e indice. |

[Evidenze e CSV](benchmarks/mandato36f/README.md) · [Handoff e comandi](MANDATO_36F_HANDOFF.md) · [Sintesi della serie](MANDATO_36_SERIES_SUMMARY.md).
