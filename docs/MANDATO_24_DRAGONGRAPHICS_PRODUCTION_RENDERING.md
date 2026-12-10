# Mandato 24 — DragonGraphics Production Rendering

## Baseline e contesto

Il renderer di riferimento è `aed92b8`, ultimo commit locale del [Mandato 23](MANDATO_23_DRAGONGRAPHICS_VISUAL_FIDELITY.md). Il riferimento storico prima del Mandato 23 è `52ee3e5`. Sono state rilette le modifiche a materiali, luce e atlante Raster, SVGF, caricamento delle texture del progetto, preset e harness, insieme ai cinque confronti originali e ai report numerici.

Il portatile usa Intel Iris Xe. Il benchmark ripete lo stesso percorso di camera nel showcase Palermo, con risoluzione interna e di output 960 × 540, presentazione `IMMEDIATE`, esposizione fissa e lo stesso profilo Neutral PBR Studio. La cattura di Palermo La Noce nell'editor è misurata separatamente.

La nuova ripetizione del binario invariato del Mandato 23 ha dato mediane di 179,73 FPS, 53,23 FPS nei 1% low e 11,07 ms al P99. Le tre ripetizioni del dossier precedente avevano dato 175,84 FPS, 39,24 FPS nei 1% low e 14,10 ms al P99. Il recupero dei 1% low sullo stesso binario mostra che una parte rilevante della variazione dei frame lenti dipende dalle condizioni di misura. Per il confronto con il nuovo renderer l'ordine prima/dopo è alternato in tre coppie, ciascuna con 180 frame di warm-up e 2.000 misurati per binario.

## Audit della pipeline

| Sistema | Stato e percorso verificato nel codice |
|---|---|
| Rendering Raster | Le impostazioni salvate passano da `EngineSettings` a `RenderSettings`. `render_frame` estrae luci e mesh, aggiorna cache e uniform, registra atlas, cielo, mesh, particelle e UI. Tone mapping, grading, nebbia, esposizione manuale e modalità diagnostiche della scena raggiungono il WGSL live. |
| Temporalità Raster | TAA, risoluzione dinamica, upscaler, motion vectors e FXAA del profilo sono dati o moduli isolati. Nel percorso Raster la scena raggiunge direttamente il target di presentazione. Manca un resolve temporale della scena separato dall'UI. L'azione FXAA dell'editor AI imposta un campo del post-process ma il frame loop non lo consuma. |
| Luce diretta e GI | La selezione delle luci, le unità fisiche, il BRDF, l'atlante e i probe a sei direzioni sono collegati. DDGI a cascata, libreria HDRI/SH9/LUT e framework dei probe locali non hanno un consumatore equivalente nel frame loop. Il controllo ambiente Raster agisce su irradiance e speculari analitici. |
| Ombre | L'atlante offre uno slot direzionale e fino a tre locali, con culling, PCF e cache a versioni. Il vecchio pass cancellava l'intero atlante quando cambiava una sola tessera. Cascate, PCSS e aggiornamento per singolo caster restano incompleti. |
| Riflessi e atmosfera | Il flag storico SSR seleziona un contributo speculare analitico. Manca la ricerca nello spazio schermo. Cielo, height fog e attenuazione delle stelle raggiungono lo shader. Nuvole procedurali e gradiente condiviso rimangono approssimazioni. |
| Materiali | Base color, ORM, normali ed emissive raggiungono i backend con i rispettivi sampler. BC1/BC5 vengono scelti per capacità con fallback RGBA. Layering, POM, trasmissione avanzata e una pipeline decal completa restano parziali o scollegati. |
| Geometria | Scene cache, culling, draw indiretti, instancing e LOD sono presenti nel runtime. Le transizioni per geometria sottile, le mesh skinned e la parità ombre/LOD restano da coprire nelle prove di gioco. |
| RTX e Hybrid | Ray query, SVGF per entità e resolve sono integrati nel percorso di produzione su GPU compatibile. Le modalità di produzione continuano a sovrapporre un risultato RTX al risultato Raster e ricompongono la UI. Serve una composizione per contributo con TLAS/BLAS incrementali. La Iris Xe non consente una prova visiva RTX. |
| PostFX ed editor | I preset funzionanti modificano tone mapper, grading, GI e bloom. Diversi campi di profilo, fra cui risoluzione interna, TAA e upscaler, non dichiarano un pass operativo. Restano da verificare gli inspector campo per campo, la persistenza e l'undo di eventuali nuovi controlli. |

## Interventi della fase di stabilizzazione

- **Atlante ombre persistente.** Il primo pass inizializza la mappa. I frame successivi caricano il depth precedente, cancellano solo i rettangoli delle tessere variate e aggiornano le relative draw call. La regione di render è limitata al rettangolo che contiene le tessere aggiornate. Le tessere immutate mantengono il proprio contenuto.
- **Mesh deformate.** L'upload di vertici skinned invalida la cache delle ombre anche se la trasformazione dell'entità è rimasta identica. Questo mantiene il depth delle ombre coerente con la posa disegnata.
- **Preparazione delle luci.** Il frame usa buffer riutilizzabili per le luci estratte, i contributi DragonFX e l'input del culler. L'ordinamento dei contributi e i limiti qualitativi sono quelli esistenti.
- **Profilazione.** Il benchmark registra P50, draw call, triangoli, lavoro ombre, attese Vulkan e i frame sopra 9,92 ms. Il flight recorder esistente dell'editor distingue simulazione, layout e tessellazione egui, estrazione, aggiornamento batch, GI e registrazione ombre.

## Benchmark Iris Xe

Mediana di tre ripetizioni, 960 × 540, stessa scena e stessa qualità. Il tempo GPU è quello dei timestamp Vulkan. Le memorie sono picchi del processo campionati durante le catture.

| Misura | Mandato 23 | Stabilizzazione | Soglia |
|---|---:|---:|---:|
| FPS medi | 189,74 | **194,89** | ≥ 183,60 |
| FPS nei 1% low | 58,48 | **61,96** | ≥ 53,15 |
| Frame medio | 5,27 ms | **5,13 ms** | |
| P50 | | 4,80 ms | |
| P95 | 7,05 ms | **6,28 ms** | |
| P99 | 9,67 ms | **8,20 ms** | ≤ 9,92 ms |
| CPU attiva media | 0,355 ms | **0,306 ms** | |
| Tempo GPU medio | 4,50 ms | **4,40 ms** | |
| RAM | 490,54 MiB | **490,14 MiB** | |
| Memoria GPU condivisa | 444,56 MiB | **442,88 MiB** | |
| Memoria GPU dedicata | 0 MiB | 0 MiB | |

Il candidato ha misurato tra 194,38 e 196,46 FPS medi. I 1% low delle tre prove sono 65,36, 61,96 e 50,29 FPS. Una ripetizione rimane sotto il target dei 1% low, mentre tutte e tre rispettano le soglie di FPS medio e P99. Le ripetizioni del binario precedente e della nuova versione si sovrappongono per alcuni valori di coda.

Nel nuovo percorso il showcase registra in media 9 draw call e 5.069 triangoli di geometria per frame. Per 2.000 frame registrati, l'atlante aggiorna 254 tessere complessive e disegna 111.506 draw call di ombra. I frame oltre 9,92 ms sono 9, 9 e 18. Nel campione mediano per FPS il tempo medio di fence è circa 4,81 ms, l'acquisizione circa 0,001 ms e la presentazione circa 0,019 ms. Le attese possono sovrapporsi al lavoro della GPU e non si sommano ai suoi timestamp. Il binario di riferimento non esporta P50, contatori di scena né distribuzione delle attese.

[Misure prima](benchmarks/mandato24/before/benchmark.json) · [Misure dopo e frame lenti](benchmarks/mandato24/after/benchmark.json) · [Ripetizione separata della baseline](benchmarks/mandato24/baseline-recheck.json) · [Script di confronto](../tools/mandato24-compare.ps1)

Dopo la correzione della proprietà delle luci, tre ulteriori prove del binario finale hanno dato mediane di 182,22 FPS medi, 51,65 FPS nei 1% low, 9,65 ms al P99 e 0,344 ms di CPU attiva. Le prime due mediane restano sotto soglia. [Ripetizione del binario finale](benchmarks/mandato24/final-recheck.json)

Un secondo confronto alternato tra baseline e binario finale ha misurato queste mediane.

| Misura | Mandato 23 | Binario finale |
|---|---:|---:|
| FPS medi | 193,32 | 178,28 |
| FPS nei 1% low | 44,27 | 47,25 |
| P95 | 6,27 ms | 7,29 ms |
| P99 | 8,12 ms | 11,26 ms |
| CPU attiva media | 0,297 ms | 0,347 ms |
| GPU media | 4,47 ms | 4,80 ms |
| RAM | 489,80 MiB | 490,41 MiB |
| Memoria GPU condivisa | 444,05 MiB | 442,38 MiB |

Il recupero iniziale non è confermato sul binario finale. Il candidato ha ripetuto i conteggi di geometria e lavoro ombre della fase di stabilizzazione, ma ha registrato tempi GPU più alti e FPS inferiori in due delle tre coppie. I dati non isolano la causa dello scarto. Le due serie del binario finale concordano nel lasciare aperto il target prestazionale su Iris Xe.

[Secondo confronto alternato, baseline](benchmarks/mandato24/final-pairs-before.json) · [Secondo confronto alternato, binario finale](benchmarks/mandato24/final-pairs-after.json)

## Immagini e sequenza

| Scena con camera ed esposizione fisse | Prima | Dopo |
|---|---|---|
| Palermo showcase | [PNG](benchmarks/mandato24/before/palermo_showcase_street.png) | [PNG](benchmarks/mandato24/after/palermo_showcase_street.png) |
| Cornell Box | [PNG](benchmarks/mandato24/before/cornell_box.png) | [PNG](benchmarks/mandato24/after/cornell_box.png) |
| Studio PBR | [PNG](benchmarks/mandato24/before/pbr_material_studio.png) | [PNG](benchmarks/mandato24/after/pbr_material_studio.png) |
| Corridoio horror | [PNG](benchmarks/mandato24/before/survival_horror_corridor.png) | [PNG](benchmarks/mandato24/after/survival_horror_corridor.png) |

Le immagini statiche servono a controllare la continuità del rendering dopo l'ottimizzazione dell'atlante. La sequenza del corridoio mostra due mesh animate con `ZombieWalk.glb`, particelle DragonFX e HUD egui. Sono stati salvati 12 fotogrammi ogni sei frame, a campionamento di 60 Hz. La sequenza permette un controllo visivo puntuale e lascia aperta la quantificazione di ghosting, shimmering e disocclusioni.

[Sequenza prima](benchmarks/mandato23/after/motion/) · [Sequenza dopo](benchmarks/mandato24/after/motion/) · [Fotogramma 36](benchmarks/mandato24/after/motion/frame-036.png) · [Fotogramma 72](benchmarks/mandato24/after/motion/frame-072.png)

## Palermo La Noce nell'editor e in gioco

Il progetto reale `MetallariVsTruzzi` è stato aperto dal commit `4bc92cc`. Sono state catturate finestre brevi in editor con la simulazione editor attiva, durante lo stesso percorso di camera e in Play In Editor. Il confronto isola il commit di stabilizzazione con la stessa scena e le stesse impostazioni locali. Ogni modalità ha una cattura per versione.

| Modalità | Frame medio prima → dopo | GPU media prima → dopo | Simulazione CPU dopo |
|---|---:|---:|---:|
| Idle | 60,11 → 69,84 ms | 58,98 → 61,85 ms | 21,20 ms |
| Camera | 64,94 → 74,37 ms | 63,73 → 66,78 ms | 29,54 ms |
| Play In Editor | 68,98 → 71,35 ms | 67,34 → 66,47 ms | 18,72 ms |

Il tempo GPU di 59–67 ms è coerente con circa 15–17 FPS e conferma che il costo osservato a Palermo è di un ordine di grandezza superiore al showcase. Il profilo dopo la stabilizzazione misura circa 2,66 milioni di triangoli e 48 draw call in idle, nonché 6–8 ms medi nel layout egui in editor. La registrazione CPU delle ombre resta sotto 0,5 ms in queste catture. Il caricamento ha indicizzato 1.000 tile urbane e attivato 14 tile, con circa 2.200 edifici e 374 strade. Le catture brevi sono compatibili con una regressione del frame medio in editor, da confermare con ripetizioni misurate. I raggruppamenti urbani grandi limitano la granularità del culling e sono un candidato da verificare con timestamp GPU per pass e confronti per densità. La RAM si attesta intorno a 1 GiB.

[Dati editor prima](benchmarks/mandato24/editor-before/) · [Dati editor dopo la stabilizzazione](benchmarks/mandato24/editor-shadow-only/) · [Profilo e cattura di Play In Editor](benchmarks/mandato24/editor-final/) · [Script di acquisizione](../tools/mandato24-profile-editor.ps1)

### Luci della scena

In precedenza l'applicazione delle preferenze di progetto cambiava colori, intensità e direzione degli attori luce. L'editor ora lascia queste proprietà all'Inspector. Il frame Raster risolve le luci effettive separatamente dai default, così il fallback torna disponibile anche dopo la rimozione dell'ultimo attore. La produzione RTX risolve l'ambiente dagli attori nella propria estrazione. I controlli rapidi indicano quando il valore è governato dalla scena. La cattura di caricamento a Palermo rileva la luce lunare a 2,35 e il cielo a 0,95, valori del progetto salvato. La validazione headless di Palermo ha caricato 71 entità, 83 materiali, tre Blueprint e sette widget e ha verificato il salvataggio e ricaricamento insieme al percorso di combattimento.

[Luci al caricamento](benchmarks/mandato24/editor-final/environment-lights.json) · [Scena reale in Play In Editor](benchmarks/mandato24/editor-final/pie.png) · [Validazione Palermo](benchmarks/mandato24/verify-palermo.json)

La cattura con i valori degli attori preservati riporta medie di 62,32 ms in idle, 62,70 ms con camera in movimento e 70,84 ms in Play In Editor. Poiché cambia l'illuminazione effettiva, questo campione è stato escluso dal confronto prestazionale controllato. L'editor segnala un campo `material_a` mancante nel file `Content/Physics/MaterialInteractions.json` sia nella baseline sia dopo le modifiche. Il clone del progetto è rimasto pulito. L'interazione con il desktop è stata interrotta dall'utente. Restano aperte la prova di selezione e modifica materiali nell'Inspector, la misura dello streaming al cambio di zona e la build standalone di Palermo.

## Stato delle consegne

| Sistema | Implementato e integrato | Numerico | Visivo | Gameplay |
|---|---|---|---|---|
| Atlante Raster con aggiornamenti selettivi | Sì | Benchmark GPU e test della cache | Quattro scene e sequenza animata | Smoke di Palermo in Play In Editor |
| Invalidazione ombra delle mesh skinned | Sì | Coperta dallo smoke con animazione senza confronto isolato per silhouette | Sequenza con due mesh skinned | Nessuna prova mirata del singolo caster in gioco |
| Riutilizzo buffer e profilazione | Sì | Tre coppie e flight recorder dell'editor | Catture di parità come controllo | Profilo Play In Editor |
| Luci della scena e default Raster | Sì | Test di risoluzione e valori di caricamento nel progetto reale | Cattura Play In Editor nel progetto reale | Smoke in Play In Editor |
| Luci della scena nel backend RTX | Sì, estrazione nel pass di produzione | Build e test unitari del workspace | Richiede GPU con ray query | Richiede GPU con ray query |
| Raster TAA, motion vectors e upscaling | Apertura rimasta dopo l'audit | | | |
| Cascate delle ombre, DDGI e riflessioni SSR/probe | Lavori residui | | | |
| Materiali avanzati, DragonVault ed estensione dello showcase | Lavori residui | | | |
| Composizione Hybrid per contributo | Lavoro residuo | | | |

## Verifiche e limiti

- Build Release e `cargo check` del workspace riusciti. La verifica del workspace in Release con un thread ha passato 636 test. La prima esecuzione parallela ha superato la soglia cronometrica del test esistente Niagara per 100.000 particelle, 102,64 ms su 80 ms, e la prova seriale è passata.
- Eseguiti separatamente tutti i sei test numerici Vulkan normalmente ignorati, compresi GGX, normali, nebbia e reproiezione SVGF. Tutti passati sulla Iris Xe. I test SVGF numerici non eseguono il renderer ray query completo.
- Smoke Vulkan riuscito con riuso dei frame, resize e streaming delle risorse. `VK_LAYER_KHRONOS_validation` è stato richiesto e il loader ha segnalato che il layer manca sul portatile. La validazione ha controllato 11 shader SPIR-V, render graph, culling dei pass e virtual texturing. Il validatore ha anche superato sette progetti di genere indipendenti e il controllo del bundle esportato minimo. [Smoke Vulkan](benchmarks/mandato24/vulkan-smoke.json) · [Validazione rendering](benchmarks/mandato24/validate-render.json) · [Validazione progetti](benchmarks/mandato24/validate-projects.json)
- `cargo fmt --all -- --check` segnala formattazione già presente nella baseline, tra cui `engine_ai/src/agent_tools.rs`. `cargo clippy --workspace --all-targets` segnala due costanti approssimate già presenti in `engine_world/src/tiled_navmesh.rs`. Il confronto Git conferma entrambe nella baseline `aed92b8`. Clippy termina con successo e avvisi disattivando soltanto `clippy::approx_constant` per l'esecuzione di verifica.
- La Iris Xe ha eseguito il fallback Raster Vulkan. La validazione di Raster, RTX e Hybrid a 1080p sulla RTX 3060, il target 60 FPS e il confronto High/Ultra restano senza misure.

## Commit

- `daa22a2` aggiorna l'atlante ombre persistente e la profilazione, con gli script di confronto.
- `61b8feb` preserva le proprietà degli attori luce e la disponibilità dei default di progetto.
- Il commit della documentazione archivia dati grezzi, catture statiche e sequenza.
