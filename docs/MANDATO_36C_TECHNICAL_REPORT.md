# Mandato 36-C — Rendering e animazione GPU

**Checkpoint parziale** su `mandato-36c`, base `6b113e2` e baseline storica `2e6e03d`. I cinque commit di 36-B sono presenti nell'ordine documentato; `origin/main` coincideva con `2e6e03d` dopo il fetch. Nessun push. Gli SHA-256 dei 15 asset locali coincidono tutti con 36-B.

## Workstation, baseline e import

Windows 10 build 19045, Ryzen 9 9900X (12 core / 24 thread), 63,56 GiB RAM visibili, RTX 5060 Ti (16.311 MiB), NVIDIA 621.47, Vulkan 1.4.357 e Rust 1.100.1. Ripetizione con lo stesso binario `2e6e03d`, SHA-256 `0BB9C81F3F3C0491E527F507A315A5C0C1B4F2DBA410661356CF64AAE9DFB2DA`, stesse quattro copie GLB e stessi alias della [baseline 36-B](MANDATO_36B_INITIAL_AUDIT.md). Tempi GPU medi 1080p:

| Scena locale | 36-B Raster / RTX Balanced | Ripetizione 36-C Raster / RTX Balanced |
|---|---:|---:|
| Drawing room | 0,493 / 2,549 ms | 0,439 / 2,677 ms |
| Edificio brutalista | 0,615 / 2,871 ms | 0,672 / 3,019 ms |
| Personaggi statici | 0,578 / 4,122 ms | 0,581 / 4,355 ms |

La ripetizione usa il binario storico: le differenze non misurano un miglioramento del codice. Il flag di contaminazione dell'harness compare su interior nel primo run e su exterior/character nel secondo. Recuperato il PNG 512×512 a 1.024 SPP con relativo JSON di convergenza in `mandato36b/docs/benchmarks/mandato35/PathTracer`; è un riferimento della **scena di calibrazione**, non del corpus locale o della sequenza Remy.

Inventory ripetuto: 2 ambienti, 3 oggetti, 4 personaggi e 6 veicoli, tutti GLB, 450.050.336 byte. I JSON combinano manifest SHA-256 e report dello scanner (mesh, triangoli, texture/risoluzioni, materiali, UV, rig, animazioni, morph, dipendenze ed errori). Nessun file danneggiato; quattro con avviso `KHR_materials_specular` parzialmente rappresentato; `scifi_girl_v.01.glb` resta incompatibile perché richiede `KHR_materials_pbrSpecularGlossiness`. Striker (115 joint) e Kimera (45) hanno skin ma non clip; nessun morph dichiarato nel corpus. Il test animato usa **Remy e Fast Run dal repository**. Nessun asset locale è incluso nei commit.

## Percorso eseguito

Il normale `render_frame` Vulkan di PIE e standalone esegue il dispatch prima di ombre, scena e Raster resolve. Per ogni mesh usa rest vertex buffer in formato nativo, indici pesati compattati (massimo 64 joint distinti), pesi normalizzati e buffer persistenti per slot. Il gruppo compute scrive posizioni/normali correnti e precedenti, con barriera `COMPUTE_SHADER → VERTEX_INPUT`. La posa precedente viene avanzata dopo una submit riuscita; un acquire/recording che non arriva alla submit non la cambia. I buffer restano vivi fino al completamento del lavoro GPU. Slot già aggiornati con la stessa coppia di pose riusano l'output. Il rendering normale non fa readback dei vertici.

| Verifica | Esito |
|---|---|
| PIE, progetto Character isolato | Screenshot `editor-character/pie-gpu-steady.png` mostra il debugger reale: 68 ossa, 7 mesh compute, 21.459 vertici, 99 matrici compatte, 7 dispatch, tempi CPU e GPU e memoria buffer. |
| Runtime standalone, [scena nativa Remy](../examples/mandato36c/CharacterStudio/) | 7 mesh, 21.459 vertici, 99 matrici, 7 dispatch; modalità CPU sullo stesso livello: 7 parti animate e zero mesh compute. Entrambi i run hanno riportato 0 errori e 0 warning Vulkan. La vista cattura parte da uno spawn elevato a fini diagnostici; non è una validazione del contatto col suolo. |
| Sequenza Raster TAA Remy/Fast Run | 24 PNG per backend. GPU: tutte e 7 le parti, 72 frame renderizzati nelle acquisizioni, fino a 5 draw opachi di deformazione nel pass velocità. Sulle repliche della posa tenuta i draw di sola deformazione scendono a zero. |
| Readback numerico Vulkan | Formato nativo `Vertex`, posa presente e precedente, due workgroup, joint 63 e indice fuori range, normali nulle e UV/colore invariati. Errore massimo contro LBS CPU sul campione: `0 m` posizione e `1,192e-7` normali. |
| CPU vs GPU, immagini TAA | Su 24 coppie: PSNR RGB medio 79,83 dB, minimo 44,66 dB; SSIM luma medio 0,999935, minimo 0,998468. Il minimo cade alla prima acquisizione, con inizializzazione della history differente. Il confronto è a pieno frame (sfondo incluso), non una misura della qualità anatomica o del ghosting. |

Il motore supporta palette distinte per mesh/personaggio. La verifica live con 250 istanze varia la fase ma usa **la stessa famiglia di rig**. Il kernel copre quattro influenze e non scrive tangenti o morph. RTX usa il fallback CPU per questa selezione; qui non è stato introdotto il refit di BLAS animate, né è verificato che la geometria deformata appaia nei raggi RTX. Il controllo CPU/GPU/Auto è nel debugger personaggi (`F8`) e agisce al successivo aggiornamento di posa. Il calcolo CPU della quota delle suole in PIE resta locale, senza readback GPU.

## Prestazioni Raster

Stessa scena, camera e risoluzione **all'interno di ogni coppia**; 48 frame di warm-up, 120 misurati, TAA, swapchain nativa, nessuno screenshot e validation disattivata durante il benchmark. I valori FPS sono l'inverso della media dei tempi wall della submission loop, non FPS di un gioco completo. Il profilo è quello del laboratorio Raster; i profili RTX Ultra e Cinematic e la matrice completa profilo × risoluzione restano da misurare.

| Remy a 1920×1080 | FPS CPU → GPU | 1% low CPU → GPU | p95 wall CPU → GPU | Compute GPU medio | Buffer compute |
|---:|---:|---:|---:|---:|---:|
| 1 | 1.614,94 → 1.565,71 | 1.222,12 → 1.144,62 | 0,733 → 0,785 ms | 0,002 ms | 6,71 MiB |
| 10 | 243,03 → 952,26 | 203,84 → 723,38 | 4,690 → 1,253 ms | 0,287 ms | 67,14 MiB |
| 50 | 48,02 → 298,77 | 44,58 → 265,63 | 21,511 → 3,684 ms | 1,559 ms | 335,67 MiB |
| 100 | 22,95 → 144,96 | 20,18 → 106,97 | 45,347 → 7,856 ms | 3,233 ms | 671,35 MiB |
| 250 | 9,45 → 59,94 | 8,25 → 51,72 | 113,515 → 17,834 ms | 8,417 ms | 1.678,37 MiB |

Per un personaggio a 720p, 1440p e 4K: **1.660,94 → 2.420,12**, **1.111,01 → 1.052,90**, **575,42 → 557,04 FPS**. A 250 personaggi il carico è 5.364.750 vertici animati, 1.751 draw, 8.799.012 triangoli; il gruppo GPU riduce il tempo CPU di preparazione pose/vertici ma aumenta memoria e costo GPU. Non c'è un guadagno wall uniforme per personaggi singoli. Il [CSV](benchmarks/mandato36c/skinning.csv) include p50/p99, tempi CPU/GPU, RAM, VRAM, draw e vertici, e consente di distinguere il costo di animazione da quello di invio della posa.

## Validation e regressioni

- SDK **LunarG Windows x64 1.4.363.1**, firma Authenticode valida, estratto con l'opzione ufficiale `copy_only=1` sotto la directory temporanea. `VK_LAYER_PATH` impostato solo nei processi di verifica. `vulkaninfo --summary` enumera `VK_LAYER_KHRONOS_validation` 1.4.363.
- `VUID-vkUpdateDescriptorSets-None-03047` era presente anche nel binario `2e6e03d` con Remy CPU: la resolve riscriveva descrittori condivisi mentre un altro slot li usava. Ora li mantiene stabili e attende le fence soltanto quando cambiano le risorse. Nel run finale Remy GPU, CPU e PIE: nessun errore core/sync rilevato nei log.
- Un test renderer opt-in ha evidenziato la decorazione `ArrayStride` illegale sulla memoria workgroup del sort Niagara (`10684`). La correzione finale esegue il sort in-place nello storage buffer e gestisce anche batch di lunghezza non potenza di due.
- Il workspace seriale ha passato **741 test**, zero fallimenti, 26 ignorati; a parte sono passati tutti i **26 opt-in** con la layer attiva e zero errori di validazione rilevati. **13 test DragonVault** passati da una directory esterna.
- Un run workspace parallelo, durante un precedente smoke editor, ha fallito il limite temporale `warm_us <= cold_us + 500` in `engine_world::geometry_kernel`. Il codice di quell'asserzione non è stato alterato; il controllo è passato nel workspace seriale.

## Stato per workstream

| WS | Stato | Evidenza o limite |
|---|---|---|
| 00 | `VERIFIED_LIVE` | Hardware, commit, baseline, path tracer e layer ufficiale recuperati. |
| 01 | `PARTIAL` | Raster, PIE e standalone `VERIFIED_LIVE`; tangenti skinnate, morph, 8 pesi e BLAS dinamico aperti. Più rig distinti da provare in una stessa scena. |
| 02 | `PARTIAL` | Due pose e riuso slot verificati, draw motion Raster osservati, descriptor TAA corretti. Mancano dump numerico per-pixel, cut/teleport, casi morph e upscaler SDK. Nessuna attivazione DLSS/FG verificata. |
| 03 | `PARTIAL` | Riproduzione glTF/clip Remy, assi e strutture ereditati. Workflow import → retarget → controller e clip per Striker/Kimera aperti. |
| 04 | `PARTIAL` | Catture personaggio reale; nessuna nuova validazione di pelle/occhi/cloth o studio materiali controllato. |
| 05 | `PARTIAL` | Inventario ricorsivo e problemi glTF riprodotti. Spec/gloss required e UV multiple eterogenee ancora da supportare. |
| 06 | `PARTIAL` | Corretta la vita dei binding nel resolve normale. Pipeline texture e colore non qualificata nel suo complesso. |
| 07 | `PARTIAL` | Baseline e probe RTX ereditati ripetuti. Parità illuminazione/ombre/GI su scene reali, refit e profiling pass aperti. |
| 08 | `PARTIAL` | Evitati upload bulk dei vertici GPU, riusati buffer/palette per slot e misurato il costo fino a 250 istanze. Pooling e budget/eviction da consolidare. |
| 09 | `PARTIAL` | Fixture nativa Character caricata in editor PIE e runtime. Automotive, Interior e Combat come progetti giocabili non consegnati. |
| 10 | `PARTIAL` | 720p/1080p/1440p/4K Raster, 1–250 a 1080p, sequenze e metriche. Mancano profili completi e matrice comparativa RTX animata. |
| 11 | `PARTIAL` | Selettore skinning, scheletro preesistente e contatori reali verificati in PIE. Inspector dei pesi sorgente per mesh/vertice integrato; heatmap nel viewport, retarget UI e strumenti materiali aperti. |
| 12 | `PARTIAL` | Suite workspace e opt-in, runtime/PIE e controlli validation mirati; soak, resize/cambio scena ripetuti e audit leak da completare. |
| 13 | `PARTIAL` | Criteri di chiusura complessivi non raggiunti. |
| 14 | `PARTIAL` | Rapporto di checkpoint, benchmark, catture e handoff disponibili. |
