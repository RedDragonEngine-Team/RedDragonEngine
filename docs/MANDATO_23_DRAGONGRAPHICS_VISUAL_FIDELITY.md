# Mandato 23 — DragonGraphics Visual Fidelity

## Baseline e perimetro

Il riferimento per il codice del renderer è `52ee3e5`, che include il lavoro di Michele. Per ripetere il confronto si usa lo stesso harness del showcase con renderer precedente e aggiornato. Le quattro fixture riutilizzano il corridoio Survival Horror, il PBR Material Studio, Cornell Box e la strada mediterranea. Uno snapshot separato del gioco Metallari vs Truzzi è disponibile nel checkout di prova al commit `4bc92cc`. Non è stato utilizzato Sponza.

Il portatile dispone di Intel Iris Xe Graphics con driver Windows 32.0.101.7088. Lo smoke test Vulkan iniziale ha eseguito draw diretti e indiretti, upload e screenshot. Il riferimento prestazionale del mandato resta la RTX 3060 da 12 GB.

## Audit del frame loop

| Area | Stato iniziale osservato nel codice |
|---|---|
| Illuminazione Raster | Luce diretta, atlante ombre locale, GI a sei direzioni e risposta ambientale analitica. DDGI a cascata, libreria HDRI con SH9/LUT e framework di reflection probe esistono ma non alimentano il frame loop osservato. |
| Ombre | L'atlante Raster ha uno slot solare e fino a tre slot locali. L'ordinamento dei contributi diretti e la selezione delle ombre condividono la stessa lista, che perde la preferenza di ombra dei singoli attori. PCSS, cascades e GTAO completo restano da verificare o integrare. |
| Materiali | Raster e RTX di produzione hanno percorsi di campionamento per base color, normal, ORM ed emissive. La libreria PBR generata può applicare due volte i fattori già contenuti nelle mappe. Le mappe compresse richiedono capacità Vulkan esplicite. |
| Riflessi | Il percorso Raster valuta una risposta ambientale analitica dietro l'impostazione nominale SSR. Non traccia lo schermo e non usa reflection probe locali. RTX può tracciare raggi secondari e vedere fuori inquadratura. |
| Atmosfera | L'integrale di height fog è già collegato al Raster e all'RTX opt-in. Il cielo Raster e quello di produzione RTX usano approssimazioni differenti. |
| Temporale | Raster usa il resolve finale senza una storia TAA operativa. I controlli di profilo non attestano un upscaler attivo. L'RTX di produzione usa una storia SVGF basata su riproiezione, normali e profondità. La geometria animata può ricostruire la scena RTX e invalidare tutta la storia. |
| Composizione | Il percorso ibrido registra Raster, sovrascrive l'immagine con il risultato RTX e ricompone la UI. Gli effetti non costituiscono un ibrido per-pass e i timestamp di un singolo pass non rappresentano l'intero frame ibrido. |

Il miglioramento viene valutato sui buffer e sulle immagini renderizzate a camera, risoluzione ed esposizione fisse. I profili estetici sono una prova distinta. Non si può dedurre equivalenza Raster/RTX o il target di 60 FPS a 1080p da un risultato della sola Iris Xe.

## Correzioni

- **Ombre Raster.** L'atlante sceglie, tra le luci che raggiungono lo shader, soltanto quelle con emissione positiva e ombre abilitate. Una luce di riempimento continua a contribuire al BRDF senza occupare una tessera. Dopo il clear completo, le tessere inattive invalidano la cache così da essere renderizzate quando tornano in uso. File `area_lights.rs`, `shadow_cache.rs` e `vulkan/render_frame.rs`.
- **Illuminazione indiretta.** Il cielo e il suolo forniscono la base ambiente. I probe Raster esistenti aggiungono il rimbalzo solare usando l'intensità effettiva del sole. Il controllo del rimbalzo interviene una sola volta e il termine speculare indiretto rispetta lo zero. File `gi.rs`, `shaders.rs` e `vulkan/render_frame.rs`.
- **Atmosfera e ambiente speculare.** Il cielo Raster, la tinta della nebbia e il riflesso analitico usano i colori della scena. Gli highlight artificiali del vecchio studio sono stati rimossi. Nuvole e stelle restano procedurali. La luminanza del fondo attenua stelle e luna quando il cielo è ancora chiaro, anche con una luce diretta debole. File `sky_environment.wgsl`, `shaders.rs`, `vulkan_renderer.rs` e `vulkan/render_frame.rs`.
- **Materiali DragonVault.** Le mappe di riferimento contengono già i valori assoluti. Il materiale usa fattori neutri per applicarli una volta, con decodifica sRGB del colore e classificazione traslucida del vetro. Il frame tangente condiviso ricostruisce l'orientamento da UV specchiate e proiezioni con asse Y invertito. Le mappe BC1/BC5 vengono selezionate in base alle capacità della GPU, con upload RGBA a mip completi come fallback. File `pbr_material_library.rs`, `material_normal.wgsl`, `shaders.rs`, `vulkan/rtx_production.rs`, `vulkan/textures.rs`, `vulkan/resource_manager.rs` e `vulkan_renderer.rs`.
- **Denoise RTX.** La storia e l'accumulo spaziale rispettano l'identità dell'entità, oltre a profondità e normale. Il buffer resta di 16 byte per pixel, conserva la distanza a 32 bit e codifica la normale a 16 bit per componente. L'identità resta stabile durante la vita di una build della scena e i rebuild continuano a invalidare la storia. File `vulkan/rtx_production.rs` e `vulkan/svgf_reprojection.wgsl`.
- **Profili di riferimento.** Il menu dell'editor espone Neutral Physical, Cinematic Anime e Cinematic Realistic riusando i preset ambientali. Regolano esposizione, operatore tonale, nebbia, luce indiretta, bilanciamento colore e bloom. Le luci esplicitamente definite nella scena mantengono le loro proprietà. File `crates/engine_editor/src/app/panels/top_bar.rs`.
- **Checkout del progetto portabile.** Il resolver delle texture riconosce i riferimenti legacy `projects/<nome>/...` quando la radice esplicita corrisponde al progetto. La prima cattura del gioco fuori dalla cartella abituale lasciava 21 riferimenti irrisolti. L'editor propaga la radice del progetto all'upload iniziale e al ricaricamento. I file del gioco sono rimasti intatti. File `crates/engine_assets/src/texture_path.rs`, `crates/engine_editor/src/app/events.rs` e `crates/engine_editor/src/app/project_io.rs`.

## Riproduzione delle misure

Per la baseline, applicare con cherry-pick il commit del nuovo harness `14e95e2` su un worktree a `52ee3e5`. Quel commit include la dipendenza dell'esempio da `engine_animation`. Eseguire i binari dalla radice dell'engine, con gli stessi asset. Il comando usa Vulkan Raster e registra tre processi indipendenti, ciascuno con 180 frame di warm-up e 2.000 misurati. Il benchmark riproduce un movimento camera nello showcase mediterraneo, separato dalla sequenza con personaggio e VFX.

```powershell
cargo build --release --workspace --locked
powershell.exe -NoProfile -ExecutionPolicy Bypass -File tools/mandato23-capture.ps1 -Executable target/release/dragon_graphics_ultimate.exe -Output docs/benchmarks/mandato23/after -Width 960 -Height 540
.\target\release\dragon_graphics_ultimate.exe --mandato23 target/mandato23/motion 960 540 0 motion
```

Il preset controllato è Neutral PBR Studio, con esposizione 1, bloom disattivato, scala interna 1 e camera fissa per le immagini. Il runner registra tempi reali di frame, CPU al netto delle attese dichiarate dal profiler, timestamp GPU, P95/P99, 1% low e memoria del processo. Su Windows registra anche la memoria grafica dedicata e condivisa del processo quando i contatori WDDM sono disponibili. Le allocazioni tracciate dall'allocator Vulkan sono un contatore parziale. Sulla Iris Xe la memoria condivisa non rappresenta VRAM discreta.

Per aggiungere la cattura del progetto reale, impostare `RDE_MANDATO23_PALERMO_PROJECT` alla directory del checkout nel processo che lancia il demo. Usare lo stesso commit del gioco per entrambi i binari. Perché la baseline risolva i vecchi riferimenti, eseguire il binario da una directory con `projects/MetallariVsTruzzi` e `assets` dell'engine. Questa cattura carica il livello e i materiali nel renderer del showcase e registra il numero di entità e di materiali caricati.

## Evidenze

| Ambiente Raster | Prima | Dopo |
|---|---|---|
| Survival Horror Corridor | [PNG](benchmarks/mandato23/before/survival_horror_corridor.png) | [PNG](benchmarks/mandato23/after/survival_horror_corridor.png) |
| PBR Material Studio | [PNG](benchmarks/mandato23/before/pbr_material_studio.png) | [PNG](benchmarks/mandato23/after/pbr_material_studio.png) |
| Cornell Box | [PNG](benchmarks/mandato23/before/cornell_box.png) | [PNG](benchmarks/mandato23/after/cornell_box.png) |
| Strada mediterranea del showcase | [PNG](benchmarks/mandato23/before/palermo_showcase_street.png) | [PNG](benchmarks/mandato23/after/palermo_showcase_street.png) |
| Metallari vs Truzzi, Palermo La Noce | [PNG](benchmarks/mandato23/before/metallari_vs_truzzi.png) | [PNG](benchmarks/mandato23/after/metallari_vs_truzzi.png) |

La sequenza dinamica Raster contiene 12 fotogrammi originali a intervalli di sei frame. Il personaggio usa due mesh deformate con lo scheletro di `ZombieWalk.glb`. Il controller DragonFX ha raggiunto 115 particelle e l'HUD è disegnato dalla UI Vulkan nel frame. [Metadati della sequenza](benchmarks/mandato23/after/motion/motion.json) · [Fotogramma di esempio](benchmarks/mandato23/after/motion/frame-048.png)

Nel PBR Studio entrambe le versioni hanno caricato tutti i 20 materiali testurizzati. Con i fattori applicati una volta, asfalto e gomma recuperano dettaglio e la finitura di legno e metalli è più distinta. Il cielo neutro perde l'orizzonte arancione. Cornell mostra una transizione più continua nei riflessi sferici. Nel corridoio le ombre sottili cambiano, ma la geometria e la palette di base restano visibilmente semplici. A Palermo La Noce entrambe le catture contano 71 entità e 17 materiali caricati, con zero percorsi irrisolti. La piazza conserva le texture e nella nuova immagine si vedono più dettaglio ravvicinato e una luce fredda più evidente sul manto stradale. Restano visibili aliasing sulle ringhiere e ombre locali irregolari.

## Benchmark Raster su Iris Xe

Mediana delle tre ripetizioni per ciascuna metrica. Risoluzione interna e di output 960 × 540, presentazione `IMMEDIATE`, profilo Neutral PBR Studio. Ogni ripetizione misura 2.000 frame interi di rendering dopo 180 di warm-up. Questa scena è un benchmark del renderer con camera in movimento.

| Metrica | Prima | Dopo |
|---|---:|---:|
| FPS medi per ripetizione | 183,60 | 175,84 |
| Tempo frame medio | 5,45 ms | 5,69 ms |
| P95 frame | 6,93 ms | 7,92 ms |
| P99 frame | 9,92 ms | 14,10 ms |
| 1% low | 53,15 FPS | 39,24 FPS |
| Tempo CPU attivo medio | 0,396 ms | 0,508 ms |
| Timestamp GPU medio | 4,603 ms | 4,613 ms |
| Picco RAM del processo | 489,53 MiB | 489,96 MiB |
| Picco memoria GPU condivisa WDDM | 444,56 MiB | 442,13 MiB |
| Picco memoria GPU dedicata WDDM | 0 MiB | 0 MiB |

Il tempo GPU medio è sostanzialmente stabile. In questa misura i FPS medi calano del 4,2% e i tempi di coda peggiorano. L'aumento della CPU attiva è misurato, ma i dati raccolti non attribuiscono il peggioramento a un singolo pass. I picchi WDDM e di RAM coprono l'intero processo, compreso il caricamento delle scene. [Tre ripetizioni prima](benchmarks/mandato23/before/benchmark.json) · [Tre ripetizioni dopo](benchmarks/mandato23/after/benchmark.json) · [Configurazione prima](benchmarks/mandato23/before/render.json) · [Configurazione dopo](benchmarks/mandato23/after/render.json)

## Verifiche

- Build Release e test Release del workspace. **635 test passati**, sei prove GPU opt-in eseguite a parte.
- Le sei prove Vulkan sulla Iris Xe hanno verificato GGX, normali condivise, height fog e i controlli SVGF su profondità, movimento e identità della superficie.
- `validate-render` ha verificato 11 shader SPIR-V, render graph e 112 eviction sintetiche. `validate-projects` ha verificato sette progetti di fixture. [Report renderer](benchmarks/mandato23/validate-render.json) · [Report progetti](benchmarks/mandato23/validate-projects.json)
- `bench-vulkan --validation-smoke` ha eseguito percorsi diretti e indiretti, upload e screenshot sulla Iris Xe. I Vulkan Validation Layers non erano attivi. [Report Vulkan](benchmarks/mandato23/vulkan-smoke.json)
- L'editor Release ha aperto il progetto reale dal checkout isolato. Il bridge ha osservato 109 entità dopo lo streaming e il log di avvio non ha registrato fallback per le texture. La cattura dell'editor è una verifica di avvio e caricamento del livello. [Schermata dell'editor](benchmarks/mandato23/after/editor-palermo-final.png) · [Esito avvio](benchmarks/mandato23/after/editor-final-verification.json)

## Condizioni ancora aperte

- **RTX 3060 e movimento.** La Iris Xe non espone Vulkan ray query o acceleration structure. Le prove numeriche del filtro non misurano il comportamento in produzione con disocclusioni, oggetti animati, raggi riflessi e trasparenze. Restano da ripetere a 1080p i benchmark di gameplay completo, le prove Raster/RTX accoppiate e la misura della VRAM discreta.
- **Temporalità Raster.** La sequenza di movimento mostra la composizione reale di camera, personaggio, particelle e UI. Resta senza TAA live e non misura la qualità temporale RTX.
- **Riflessi e atmosfera.** Il riflesso Raster resta analitico. HDRI e probe locali, SSR con fallback energetico, diffusione atmosferica volumetrica e composizione ibrida per contributo restano da collegare e verificare.
- **Materiali e geometrie.** Correzione del campionamento e delle mappe esistenti. POM, layering avanzato, workflow di bevel, decal, transmission e clear coat con riferimento fisico non sono certificati da queste prove. Gli asset del corridoio e della strada del showcase restano semplici.
- **Compatibilità e livelli di validazione.** La GPU effettivamente provata è Intel. Per attestare il fallback RGBA su hardware senza BC e la parità su AMD/NVIDIA servono altri adattatori.
